//! Rain radar from RainViewer over a map from OpenStreetMap. Neither needs a key or an account.
//!
//! RainViewer allows personal use: the past two hours in steps of ten minutes, zoom 7 at most and 100
//! requests a minute. One picture a step is all that is asked for here, and only while the radar is
//! open. OpenStreetMap asks for its tiles to be kept, a name in the request and its credit in sight.
use crate::net;
use crate::settings::{self, Place};
use serde_json::json;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::time::{Duration, SystemTime};

pub type Picture = SharedPixelBuffer<Rgba8Pixel>;
pub const ZOOM: std::ops::RangeInclusive<u32> = 5..=7;
/// What is cut out of the middle of a 512 pixel radar picture. The screen shows it one and a half times as large.
const CUT: (u32, u32) = (484, 246);
const MAP: (u32, u32) = (726, 368);

#[derive(Clone, Debug, PartialEq)]
pub struct Step { pub time: i64, pub path: String }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List { pub host: String, pub steps: Vec<Step> }

pub fn list() -> Result<List, String> {
    let url = format!("{}/public/weather-maps.json", net::base("THINGREVIVED_RADAR", "https://api.rainviewer.com"));
    let v = net::Want { name: "radar.list", with: json!({}), url, secs: 15 }.json()?;
    let host = v["host"].as_str().unwrap_or("").trim_end_matches('/').to_string();
    let theirs = host.strip_prefix("https://").is_some_and(|h| h.split('/').next().is_some_and(|h| h.ends_with(".rainviewer.com")));
    if !theirs && std::env::var_os("THINGREVIVED_RADAR").is_none() { return Err("unexpected picture address".into()); }
    let steps: Vec<Step> = v["radar"]["past"].as_array().into_iter().flatten().filter_map(|s| Some(Step { time: s["time"].as_i64()?, path: s["path"].as_str()?.into() })).collect();
    if steps.is_empty() { return Err("no radar pictures".into()); }
    Ok(List { host, steps })
}

pub fn picture(host: &str, s: &Step, p: &Place, zoom: u32) -> Result<Picture, String> {
    // colours: 2 is Universal Blue, the one that is left; smoothed, with snow in its own colours
    let with = json!({ "path": s.path, "zoom": zoom, "lat": dotted(p.lat), "lon": dotted(p.lon) });
    let b = net::Want { name: "radar.picture", with, url: format!("{host}{}/512/{zoom}/{}/{}/2/1_1.png", s.path, dotted(p.lat), dotted(p.lon)), secs: 20 }.bytes(2 << 20)?;
    let (w, h, px) = png(&b)?;
    cut(&px, w, h, (w.saturating_sub(CUT.0)) / 2, (h.saturating_sub(CUT.1)) / 2, CUT.0, CUT.1).ok_or("a picture of the wrong size".into())
}
/// Two decimals, about a kilometre, like the forecast. The address needs the dot.
fn dotted(v: f64) -> String { format!("{v:.2}") }

/// The place in the pixels of a world made of 256 pixel tiles.
fn world(p: &Place, zoom: u32) -> (f64, f64) {
    let size = 256.0 * f64::from(1u32 << zoom);
    let lat = p.lat.clamp(-85.0, 85.0).to_radians();
    ((p.lon + 180.0) / 360.0 * size, (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0 * size)
}

/// The map under the radar, darkened. A radar picture of 512 pixels covers what 512 pixels of tiles
/// one zoom further in do.
pub fn map(p: &Place, zoom: u32) -> Result<Picture, String> {
    let z = zoom + 1;
    let (x, y) = world(&Place { lat: (p.lat * 100.0).round() / 100.0, lon: (p.lon * 100.0).round() / 100.0, name: String::new() }, z);
    let (left, top) = ((x - f64::from(CUT.0) / 2.0).round() as i64, (y - f64::from(CUT.1) / 2.0).round() as i64);
    let across = 1i64 << z;
    let mut out = vec![0u8; (CUT.0 * CUT.1 * 3) as usize];
    for ty in top.div_euclid(256)..=(top + i64::from(CUT.1) - 1).div_euclid(256) {
        if ty < 0 || ty >= across { continue; }
        for tx in left.div_euclid(256)..=(left + i64::from(CUT.0) - 1).div_euclid(256) {
            let (w, h, px) = png(&tile(z, tx.rem_euclid(across), ty)?)?;
            if w != 256 || h != 256 { return Err("a map tile of the wrong size".into()); }
            for j in 0..256i64 {
                let row = ty * 256 + j - top;
                if row < 0 || row >= i64::from(CUT.1) { continue; }
                for i in 0..256i64 {
                    let col = tx * 256 + i - left;
                    if col < 0 || col >= i64::from(CUT.0) { continue; }
                    let (from, to) = (((j * 256 + i) * 4) as usize, ((row * i64::from(CUT.0) + col) * 3) as usize);
                    out[to..to + 3].copy_from_slice(&dark([px[from], px[from + 1], px[from + 2]]));
                }
            }
        }
    }
    use fast_image_resize::{images::Image, PixelType, Resizer};
    let src = Image::from_vec_u8(CUT.0, CUT.1, out, PixelType::U8x3).map_err(|e| e.to_string())?;
    let mut dst = Image::new(MAP.0, MAP.1, PixelType::U8x3);
    Resizer::new().resize(&src, &mut dst, None).map_err(|e| e.to_string())?;
    let mut b = Picture::new(MAP.0, MAP.1);
    for (d, s) in b.make_mut_slice().iter_mut().zip(dst.buffer().chunks_exact(3)) { *d = Rgba8Pixel { r: s[0], g: s[1], b: s[2], a: 255 }; }
    Ok(b)
}

/// Light paper to dark, with dark names to light ones; water keeps a little of its blue.
fn dark(c: [u8; 3]) -> [u8; 3] {
    let light = (u32::from(c[0]) * 30 + u32::from(c[1]) * 59 + u32::from(c[2]) * 11) as f32 / 100.0;
    c.map(|v| (18.0 + (255.0 - light) * 0.75 + (f32::from(v) - light) * 0.4).clamp(0.0, 255.0) as u8)
}

fn tile(z: u32, x: i64, y: i64) -> Result<Vec<u8>, String> {
    let dir = settings::dir().join("map");
    let file = dir.join(format!("{z}-{x}-{y}.png"));
    const KEEP: Duration = Duration::from_secs(30 * 86_400);
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).map_or(true, |a| a < KEEP));
    let old = std::fs::read(&file).ok().filter(|b| png(b).is_ok());
    if let (true, Some(b)) = (fresh, &old) { return Ok(b.clone()); }
    let url = format!("{}/{z}/{x}/{y}.png", net::base("THINGREVIVED_MAP", "https://tile.openstreetmap.org"));
    match (net::Want { name: "map.tile", with: json!({ "z": z, "x": x, "y": y }), url, secs: 20 }).bytes(1 << 20) {
        Ok(b) => {
            let part = dir.join(format!("{z}-{x}-{y}.part"));
            let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&part, &b)).and_then(|_| std::fs::rename(&part, &file));
            Ok(b)
        }
        Err(e) => old.ok_or(e),
    }
}

/// A small PNG, such as the icon of an app.
pub fn picture_of(b: &[u8]) -> Option<Picture> { if b.is_empty() { return None; } let (w, h, px) = png(b).ok()?; cut(&px, w, h, 0, 0, w, h) }

/// Width, height and RGBA.
fn png(b: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(b));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let (w, h) = (r.info().width, r.info().height);
    if w > 1024 || h > 1024 { return Err("too large a picture".into()); }
    let mut v = vec![0; r.output_buffer_size().ok_or("too large a picture")?];
    let i = r.next_frame(&mut v).map_err(|e| e.to_string())?;
    v.truncate(i.buffer_size());
    let out: Vec<u8> = match i.color_type {
        png::ColorType::Rgba => v,
        png::ColorType::Rgb => v.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => v.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => v.iter().flat_map(|p| [*p, *p, *p, 255]).collect(),
        png::ColorType::Indexed => return Err("palette".into()),
    };
    if out.len() != (w * h * 4) as usize { return Err("a cut off picture".into()); }
    Ok((w, h, out))
}

fn cut(px: &[u8], w: u32, h: u32, left: u32, top: u32, cw: u32, ch: u32) -> Option<Picture> {
    if left + cw > w || top + ch > h { return None; }
    let mut b = Picture::new(cw, ch);
    for (y, row) in b.make_mut_slice().chunks_exact_mut(cw as usize).enumerate() {
        let from = ((top + y as u32) * w + left) as usize * 4;
        for (d, s) in row.iter_mut().zip(px[from..].chunks_exact(4)) { *d = Rgba8Pixel { r: s[0], g: s[1], b: s[2], a: s[3] }; }
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_on_the_map() {
        let at = |lat, lon, z| world(&Place { name: String::new(), lat, lon }, z);
        assert_eq!(at(0.0, 0.0, 0), (128.0, 128.0));
        // Greenwich is on tile 63/64, 42 of zoom 7
        let (x, y) = at(51.48, 0.0, 7);
        assert_eq!((x as i64 / 256, y as i64 / 256), (64, 42));
        assert_eq!(dotted(-88.0), "-88.00");
    }
    #[test]
    fn colours_turn_over() {
        let [land, water, text] = [[242, 239, 233], [170, 211, 223], [40, 40, 40]].map(dark);
        assert!(land[0] < 45 && text[0] > 150 && water[2] > water[0]);
    }
    #[test]
    fn middle_of_a_picture() {
        let px: Vec<u8> = (0..16u8).flat_map(|i| [i, 0, 0, 255]).collect();
        let c = cut(&px, 4, 4, 1, 1, 2, 2).unwrap();
        assert_eq!(c.as_slice().iter().map(|p| p.r).collect::<Vec<_>>(), [5, 6, 9, 10]);
        assert!(cut(&px, 4, 4, 3, 1, 2, 2).is_none());
        assert!(png(b"nope").is_err());
    }
}
