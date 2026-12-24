//! Cover pictures: fetched, decoded, scaled and rounded away from the drawing thread.
//!
//! Pictures arrive in the UI at exactly the size they are drawn, with the rounded corners already
//! in the pixels. The GPU then does one textured quad per cover: no scaling, no clip layers.
use crate::net;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Want { pub url: String, pub size: u32, pub round: bool }

const MEMORY_LIMIT: usize = 24 << 20;
const DISK_LIMIT: u64 = 96 << 20;

#[derive(Default)]
struct Memory { map: HashMap<Want, (Pixels, u64)>, bytes: usize, tick: u64 }
impl Memory {
    fn get(&mut self, w: &Want) -> Option<Pixels> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(w).map(|e| { e.1 = t; e.0.clone() })
    }
    fn put(&mut self, w: Want, p: Pixels) {
        self.tick += 1;
        self.bytes += p.as_bytes().len();
        if let Some(old) = self.map.insert(w, (p, self.tick)) { self.bytes -= old.0.as_bytes().len(); }
        while self.bytes > MEMORY_LIMIT {
            let Some(k) = self.map.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()) else { break };
            if let Some(o) = self.map.remove(&k) { self.bytes -= o.0.as_bytes().len(); }
        }
    }
}

type Done = Box<dyn FnOnce(Pixels) + Send>;
#[derive(Default)]
struct Queue { now: VecDeque<(Want, Done)>, jobs: VecDeque<(Want, Done)> }

/// Who goes first. The song that is playing always does.
#[derive(Clone, Copy, PartialEq)]
pub enum Turn { Now, Scrolled, Waiting }

#[derive(Clone)]
pub struct Art { memory: Arc<Mutex<Memory>>, queue: Arc<(Mutex<Queue>, Condvar)>, trim: Sender<()> }

impl Art {
    pub fn new() -> Self {
        let (trim, rx) = channel();
        let a = Art { memory: Default::default(), queue: Arc::new((Mutex::new(Queue::default()), Condvar::new())), trim };
        for n in 0..2 {
            let a = a.clone();
            std::thread::Builder::new().name(format!("art-{n}")).spawn(move || a.work()).unwrap();
        }
        std::thread::Builder::new().name("art-trim".into()).stack_size(128 * 1024).spawn(move || {
            let mut n = 0u32;
            for _ in rx { n += 1; if n % 40 == 1 { trim_disk(); } }
        }).unwrap();
        a
    }

    pub fn cached(&self, w: &Want) -> Option<Pixels> { self.memory.lock().unwrap().get(w) }

    /// `Scrolled` goes newest first, since what just came into view matters most; `Waiting` keeps its
    /// place, so the home page fills from the top.
    pub fn load(&self, w: Want, turn: Turn, done: impl FnOnce(Pixels) + Send + 'static) {
        if w.url.is_empty() { return; }
        let (m, c) = &*self.queue;
        let mut q = m.lock().unwrap();
        let j = (w, Box::new(done) as Done);
        match turn { Turn::Now => q.now.push_back(j), Turn::Scrolled => q.jobs.push_front(j), Turn::Waiting => q.jobs.push_back(j) }
        q.jobs.truncate(200);
        c.notify_one();
    }

    fn work(self) {
        loop {
            let (w, done) = {
                let (m, c) = &*self.queue;
                let mut q = m.lock().unwrap();
                loop { if let Some(j) = q.now.pop_front().or_else(|| q.jobs.pop_front()) { break j; } q = c.wait(q).unwrap(); }
            };
            if let Some(p) = self.cached(&w) { done(p); continue; }
            match bytes(&w.url).and_then(|b| render(&b, w.size, w.round)) {
                Ok(p) => { self.memory.lock().unwrap().put(w, p.clone()); done(p); let _ = self.trim.send(()); }
                Err(e) => eprintln!("art: {e}"),
            }
        }
    }
}

fn disk() -> std::path::PathBuf { crate::settings::dir().join("art") }

fn bytes(url: &str) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    let name: String = Sha256::digest(url.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect();
    let f = disk().join(name);
    if let Ok(b) = std::fs::read(&f) { return Ok(b); }
    let b = net::get_bytes(url, 3 << 20)?;
    let _ = std::fs::create_dir_all(disk());
    let _ = std::fs::write(&f, &b);
    Ok(b)
}

fn trim_disk() {
    let Ok(rd) = std::fs::read_dir(disk()) else { return };
    let mut v: Vec<_> = rd.flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    let mut total: u64 = v.iter().map(|x| x.1).sum();
    v.sort();
    for (_, len, p) in v { if total <= DISK_LIMIT { break; } if std::fs::remove_file(p).is_ok() { total -= len; } }
}

/// JPEG to a square of exactly `size` pixels with baked corners.
pub fn render(jpeg: &[u8], size: u32, round: bool) -> Result<Pixels, String> {
    use fast_image_resize as fir;
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let opt = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA).set_max_width(2000).set_max_height(2000);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(jpeg), opt);
    let px = d.decode().map_err(|e| format!("{e:?}"))?;
    let (w, h) = d.dimensions().ok_or("no size")?;
    let side = w.min(h);
    let mut out = Pixels::new(size, size);
    let src = fir::images::ImageRef::new(w as u32, h as u32, &px, fir::PixelType::U8x4).map_err(|e| e.to_string())?;
    let mut dst = fir::images::Image::from_slice_u8(size, size, out.make_mut_bytes(), fir::PixelType::U8x4).map_err(|e| e.to_string())?;
    let o = fir::ResizeOptions::new()
        .crop(((w - side) / 2) as f64, ((h - side) / 2) as f64, side as f64, side as f64)
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
        .use_alpha(false);
    fir::Resizer::new().resize(&src, &mut dst, &o).map_err(|e| e.to_string())?;
    corners(&mut out, if round { size as f32 / 2.0 } else { (size as f32 * 0.045).max(4.0) });
    Ok(out)
}

fn corners(p: &mut Pixels, r: f32) {
    let n = p.width() as usize;
    let reach = r.ceil() as usize;
    let s = p.make_mut_slice();
    for y in 0..reach.min(n) {
        for x in 0..reach.min(n) {
            let (dx, dy) = (r - x as f32 - 0.5, r - y as f32 - 0.5);
            if dx <= 0.0 || dy <= 0.0 { continue; }
            let a = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if a >= 1.0 { continue; }
            for (cx, cy) in [(x, y), (n - 1 - x, y), (x, n - 1 - y), (n - 1 - x, n - 1 - y)] { s[cy * n + cx].a = (a * 255.0) as u8; }
        }
    }
}

/// A calm background shade from a cover: the strongest hue, held dark enough for white text.
pub fn tint(p: &Pixels) -> (u8, u8, u8) {
    let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0.001f32);
    for q in p.as_slice().iter().step_by(17) {
        let (x, y, z) = (q.r as f32, q.g as f32, q.b as f32);
        let (hi, lo) = (x.max(y).max(z), x.min(y).min(z));
        let w = 0.05 + (hi - lo) / 255.0;
        r += x * w; g += y * w; b += z * w; n += w;
    }
    let (r, g, b) = (r / n, g / n, b / n);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let k = (72.0 / lum.max(1.0)).min(1.0);
    ((r * k) as u8, (g * k) as u8, (b * k) as u8)
}

/// A cover for a song known only by name, from MusicBrainz and the Cover Art Archive.
pub fn find_cover(title: &str, artist: &str, album: &str) -> Result<Option<String>, String> {
    let mb = net::base("THINGREVIVED_MB", "https://musicbrainz.org");
    let caa = net::base("THINGREVIVED_CAA", "https://coverartarchive.org");
    let clean = |s: &str| s.replace(['"', '\\'], " ");
    let artist = artist.split([',', ';']).next().unwrap_or("").trim().to_string();
    let mut tries = Vec::new();
    if !album.is_empty() { tries.push((format!("{mb}/ws/2/release?fmt=json&limit=6&query="), format!("release:\"{}\" AND artist:\"{}\"", clean(crate::lyrics::plain_title(album)), clean(&artist)), "releases")); }
    tries.push((format!("{mb}/ws/2/recording?fmt=json&limit=4&query="), format!("recording:\"{}\" AND artist:\"{}\"", clean(crate::lyrics::plain_title(title)), clean(&artist)), "recordings"));
    for (i, (url, q, field)) in tries.into_iter().enumerate() {
        if i > 0 { std::thread::sleep(std::time::Duration::from_millis(1100)); } // their limit is one a second
        let v = net::get_json(&format!("{url}{}", net::encode(&q)))?;
        let mut ids = Vec::new();
        for x in v[field].as_array().into_iter().flatten() {
            if x["score"].as_i64().unwrap_or(0) < 85 { continue; }
            if field == "releases" { ids.extend(x["id"].as_str().map(String::from)); }
            else { ids.extend(x["releases"].as_array().into_iter().flatten().take(3).filter_map(|r| r["id"].as_str().map(String::from))); }
        }
        for id in ids.iter().take(4) {
            let u = format!("{caa}/release/{id}/front-500");
            if bytes(&u).is_ok() { return Ok(Some(u)); }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounds_corners_and_keeps_centre() {
        let mut p = Pixels::new(100, 100);
        for q in p.make_mut_slice() { *q = Rgba8Pixel { r: 200, g: 40, b: 40, a: 255 }; }
        corners(&mut p, 50.0);
        let s = p.as_slice();
        assert_eq!(s[0].a, 0);
        assert_eq!(s[50 * 100 + 50].a, 255);
        let (r, g, _) = tint(&p);
        assert!(r > g && r < 200);
    }
    #[test]
    fn memory_is_bounded() {
        let mut m = Memory::default();
        for i in 0..100 { m.put(Want { url: i.to_string(), size: 320, round: false }, Pixels::new(320, 320)); }
        assert!(m.bytes <= MEMORY_LIMIT);
        assert!(m.get(&Want { url: "99".into(), size: 320, round: false }).is_some());
        assert!(m.get(&Want { url: "0".into(), size: 320, round: false }).is_none());
    }
    #[test]
    fn bad_jpeg_is_an_error() { assert!(render(b"nope", 64, false).is_err()); }
}
