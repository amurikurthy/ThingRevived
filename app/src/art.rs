//! Cover pictures: fetched, decoded, scaled and rounded away from the drawing thread.
//!
//! Pictures arrive in the UI at exactly the size they are drawn, with the rounded corners already
//! in the pixels. The GPU then does one textured quad per cover: no scaling, no clip layers.
use crate::models::sizes;
use crate::net;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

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

/// Who goes first. The song that is playing always does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn { Now, Scrolled, Waiting }

/// One cover that is still wanted. It stays here until it arrives, however often the link drops.
struct Wanted { turn: Turn, order: i64, tries: u32, after: Instant, busy: bool, done: Vec<Done> }
#[derive(Default)]
struct Queue { wanted: HashMap<Want, Wanted>, seen: Vec<Want>, count: i64 }
impl Queue {
    /// Playing now, then what is on screen from the top left, then what scrolled by last, then the rest
    /// of the home page in its order.
    fn next(&self, now: Instant) -> Result<Want, Option<Instant>> {
        let rank = |w: &Want, x: &Wanted| match x.turn {
            Turn::Now => (0, x.order),
            _ => match (self.seen.iter().position(|s| s == w), x.turn) { (Some(i), _) => (1, i as i64), (None, Turn::Scrolled) => (2, -x.order), _ => (3, x.order) },
        };
        let idle = || self.wanted.iter().filter(|(_, x)| !x.busy);
        match idle().filter(|(_, x)| x.after <= now).min_by_key(|(w, x)| rank(w, x)) {
            Some((w, _)) => Ok(w.clone()),
            None => Err(idle().map(|(_, x)| x.after).min()),
        }
    }
    fn add(&mut self, w: Want, turn: Turn, done: Done) {
        self.count += 1;
        let order = self.count;
        let x = self.wanted.entry(w).or_insert_with(|| Wanted { turn, order, tries: 0, after: Instant::now(), busy: false, done: vec![] });
        if turn != Turn::Waiting && x.turn != Turn::Now { x.turn = turn; x.order = order; }
        x.done.push(done);
    }
    fn failed(&mut self, w: &Want, gone: bool) {
        // a hole on the screen is not left there for long
        let most = if self.seen.contains(w) { 4 } else { 30 };
        if let Some(x) = self.wanted.get_mut(w) {
            x.busy = false;
            x.tries += 1;
            // a song that has been skipped must not hold up the page
            if x.turn == Turn::Now && x.tries > 3 { x.turn = Turn::Waiting; }
            x.after = Instant::now() + Duration::from_secs(if gone { 600 } else { (1 << x.tries.min(5)).min(most) });
        }
    }
}

#[derive(Clone)]
pub struct Art { memory: Arc<Mutex<Memory>>, queue: Arc<(Mutex<Queue>, Condvar)>, trim: Sender<()> }

impl Art {
    pub fn new() -> Self {
        let (trim, rx) = channel();
        let a = Art { memory: Default::default(), queue: Default::default(), trim };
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
        self.queue.0.lock().unwrap().add(w, turn, Box::new(done));
        self.queue.1.notify_one();
    }
    /// What is on screen, best first. These overtake everything but the song that is playing.
    pub fn look(&self, seen: Vec<Want>) { self.queue.0.lock().unwrap().seen = seen; }
    /// The connection is back: ask again now for all that failed.
    pub fn hurry(&self) {
        let now = Instant::now();
        for x in self.queue.0.lock().unwrap().wanted.values_mut() { x.after = now; }
        self.queue.1.notify_all();
    }

    fn work(self) {
        let (m, c) = &*self.queue;
        loop {
            let w = {
                let mut q = m.lock().unwrap();
                loop {
                    match q.next(Instant::now()) {
                        Ok(w) => { if let Some(x) = q.wanted.get_mut(&w) { x.busy = true; } break w; }
                        Err(None) => q = c.wait(q).unwrap(),
                        Err(Some(t)) => q = c.wait_timeout(q, t.saturating_duration_since(Instant::now()) + Duration::from_millis(1)).unwrap().0,
                    }
                }
            };
            let got = match self.cached(&w) { Some(p) => Ok(p), None => fetch(&w) };
            match got {
                Ok(p) => {
                    self.memory.lock().unwrap().put(w.clone(), p.clone());
                    let done = m.lock().unwrap().wanted.remove(&w).map(|x| x.done).unwrap_or_default();
                    for d in done { d(p.clone()); }
                    let _ = self.trim.send(());
                }
                Err((e, gone)) => { crate::link::say_once("covers", &e); m.lock().unwrap().failed(&w, gone); }
            }
        }
    }
}

/// The error says whether asking again soon is pointless.
fn fetch(w: &Want) -> Result<Pixels, (String, bool)> {
    let b = bytes(&w.url, w.size).map_err(|e| { let gone = e.starts_with("status 4"); (e, gone) })?;
    render(&b, w.size, w.round).map_err(|e| {
        for f in kept(&w.url, w.size) { let _ = std::fs::remove_file(f); } // half a picture must not be kept
        (e, false)
    })
}

fn disk() -> std::path::PathBuf { crate::settings::dir().join("art") }

fn file(url: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    disk().join(Sha256::digest(url.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Pictures come from the phone cut to one of three sizes. A larger one that is here already will do.
fn kept(url: &str, size: u32) -> Vec<std::path::PathBuf> { sizes().into_iter().filter(|s| *s >= size).map(|s| file(&format!("{url}@{s}"))).collect() }

fn bytes(url: &str, size: u32) -> Result<Vec<u8>, String> {
    for f in kept(url, size) { if let Ok(b) = std::fs::read(&f) { return Ok(b); } }
    let cut = sizes().into_iter().find(|s| *s >= size).unwrap_or(size);
    let f = file(&format!("{url}@{cut}"));
    let b = net::bytes("cover", serde_json::json!({ "url": url, "size": cut }), 20)?;
    let _ = std::fs::create_dir_all(disk());
    // whole or not at all, so pulling the plug never leaves half a picture
    let t = f.with_extension(format!("{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_digit(), ""));
    if std::fs::write(&t, &b).and_then(|_| std::fs::rename(&t, &f)).is_err() { let _ = std::fs::remove_file(&t); }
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

/// A cover for a song known only by name: what the phone's own player shows, or else from MusicBrainz and
/// the Cover Art Archive.
pub fn find_cover(title: &str, artist: &str, album: &str, linked: impl Fn() -> Option<String>) -> Result<Option<String>, String> {
    let mine = net::json("cover.now", serde_json::json!({ "title": title, "artist": artist }), 6)?.as_str().map(String::from);
    if mine.as_ref().is_some_and(|u| !u.ends_with("-plain")) { return Ok(mine); }
    if let Some(u) = linked().filter(|u| !u.is_empty()) { return Ok(Some(u)); }
    let clean = |s: &str| s.replace(['"', '\\'], " ");
    let artist = artist.split([',', ';']).next().unwrap_or("").trim().to_string();
    let mut tries = Vec::new();
    if !album.is_empty() { tries.push((format!("release:\"{}\" AND artist:\"{}\"", clean(crate::lyrics::plain_title(album)), clean(&artist)), "releases")); }
    tries.push((format!("recording:\"{}\" AND artist:\"{}\"", clean(crate::lyrics::plain_title(title)), clean(&artist)), "recordings"));
    for (i, (q, field)) in tries.into_iter().enumerate() {
        if i > 0 { std::thread::sleep(Duration::from_millis(1100)); } // their limit is one a second
        let v = net::json("cover.search", serde_json::json!({ "of": field, "query": q }), 20)?;
        let mut ids = Vec::new();
        for x in v[field].as_array().into_iter().flatten() {
            if x["score"].as_i64().unwrap_or(0) < 85 { continue; }
            if field == "releases" { ids.extend(x["id"].as_str().map(String::from)); }
            else { ids.extend(x["releases"].as_array().into_iter().flatten().take(3).filter_map(|r| r["id"].as_str().map(String::from))); }
        }
        for id in ids.iter().take(4) {
            let u = format!("https://coverartarchive.org/release/{id}/front-500");
            if bytes(&u, sizes()[2]).is_ok() { return Ok(Some(u)); }
        }
    }
    // better the sign that the player itself shows than nothing
    Ok(mine)
}

/// The icon of an app: a small PNG with transparency, as Android writes it.
pub fn icon(b: &[u8]) -> Option<Pixels> {
    if b.is_empty() { return None; }
    let mut r = png::Decoder::new(std::io::Cursor::new(b)).read_info().ok()?;
    let (w, h) = (r.info().width, r.info().height);
    if w > 256 || h > 256 || r.output_color_type() != (png::ColorType::Rgba, png::BitDepth::Eight) { return None; }
    let mut p = Pixels::new(w, h);
    (r.output_buffer_size()? == p.as_bytes().len()).then_some(())?;
    r.next_frame(p.make_mut_bytes()).ok()?;
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn on_screen_goes_first_and_failures_come_back() {
        let w = |n: u32| Want { url: n.to_string(), size: 1, round: false };
        let mut q = Queue::default();
        for n in 1..=4 { q.add(w(n), Turn::Waiting, Box::new(|_| {})); }
        q.add(w(5), Turn::Scrolled, Box::new(|_| {}));
        q.add(w(6), Turn::Scrolled, Box::new(|_| {}));
        q.add(w(7), Turn::Now, Box::new(|_| {}));
        q.seen = vec![w(3), w(4)];
        let mut order = vec![];
        while let Ok(x) = q.next(Instant::now()) { order.push(x.url.clone()); q.wanted.get_mut(&x).unwrap().busy = true; }
        assert_eq!(order, ["7", "3", "4", "6", "5", "1", "2"]);
        q.failed(&w(3), false);
        let t = q.next(Instant::now()).unwrap_err().unwrap();
        assert_eq!(q.next(t).unwrap(), w(3));
    }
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
