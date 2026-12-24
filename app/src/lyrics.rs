//! Timed lyrics from LRCLIB, a free open lyrics database that needs no key.
//!
//! Lookups use only the song details the phone sends over Bluetooth. Spotify's developer policy
//! (section III, item 5) does not allow its API data to be combined with lyrics from another
//! service, so nothing from the optional Spotify link may be passed in here.
use crate::net;
use crate::bt::avrcp::Song;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics { pub synced: bool, pub lines: Vec<(u32, String)> }

/// LRC text: any number of [mm:ss.xx] stamps in front of a line.
pub fn parse_lrc(s: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for line in s.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            let tag = &rest[1..=end];
            match stamp(tag) { Some(ms) => stamps.push(ms), None => break }
            rest = rest[end + 2..].trim_start();
        }
        for ms in stamps { out.push((ms, rest.to_string())); }
    }
    out.sort_by_key(|l| l.0);
    out
}

fn stamp(t: &str) -> Option<u32> {
    let (m, s) = t.split_once(':')?;
    let (s, f) = s.split_once(['.', ':']).unwrap_or((s, "0"));
    let frac = f.get(..f.len().min(3))?;
    let ms = frac.parse::<u32>().ok()? * 10u32.pow(3 - frac.len() as u32);
    Some((m.parse::<u32>().ok()?.checked_mul(60)?.checked_add(s.parse().ok()?)?).checked_mul(1000)?.checked_add(ms)?)
}

/// Index of the line being sung at `ms`, or -1 before the first.
pub fn line_at(lines: &[(u32, String)], ms: i64) -> i32 { lines.partition_point(|l| i64::from(l.0) <= ms) as i32 - 1 }

fn from_json(v: &Value) -> Option<Lyrics> {
    if let Some(s) = v["syncedLyrics"].as_str().filter(|s| !s.is_empty()) {
        let lines = parse_lrc(s);
        if !lines.is_empty() { return Some(Lyrics { synced: true, lines }); }
    }
    let p = v["plainLyrics"].as_str().filter(|s| !s.is_empty())?;
    Some(Lyrics { synced: false, lines: p.lines().map(|l| (0, l.trim().to_string())).collect() })
}

/// "Song - Remastered 2011" and "(feat. X)" rarely match a lyrics entry.
pub fn plain_title(t: &str) -> &str {
    let mut end = t.len();
    for cut in [" - ", " (feat", " (with ", " [feat", " (Remaster", " [Remaster"] {
        if let Some(i) = t.find(cut) { if i > 0 { end = end.min(i); } }
    }
    t[..end].trim()
}

pub fn key(s: &Song) -> String { format!("{}\u{1f}{}\u{1f}{}", s.artist, plain_title(&s.title), s.duration_ms / 2000) }

fn cache_name(s: &Song) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(key(s).as_bytes());
    format!("lyrics-{}.json", h[..10].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Ok(None): the database has nothing. Err: could not ask, so try again later.
pub fn fetch(s: &Song) -> Result<Option<Lyrics>, String> {
    let name = cache_name(s);
    let cached: Option<Lyrics> = crate::settings::load(&name);
    if cached.is_some() { return Ok(cached); }
    let base = net::base("THINGREVIVED_LRCLIB", "https://lrclib.net");
    let first_artist = s.artist.split([',', ';']).next().unwrap_or("").trim();
    let q = format!("track_name={}&artist_name={}", net::encode(plain_title(&s.title)), net::encode(first_artist));
    let secs = s.duration_ms / 1000;
    let exact = net::get_json(&format!("{base}/api/get?{q}&album_name={}&duration={secs}", net::encode(&s.album)));
    let mut best = match exact { Ok(v) => from_json(&v), Err(e) if e == "status 404" => None, Err(e) => return Err(e) };
    if !best.as_ref().is_some_and(|b| b.synced) {
        let list = net::get_json(&format!("{base}/api/search?{q}"))?;
        // the same recording has the same length: within three seconds, closest first
        let mut hits: Vec<(i64, &Value)> = list.as_array().into_iter().flatten()
            .map(|v| ((v["duration"].as_f64().unwrap_or(0.0) as i64 - secs as i64).abs(), v))
            .filter(|(d, _)| *d <= 3 || secs == 0).collect();
        hits.sort_by_key(|h| h.0);
        for (_, v) in hits {
            match from_json(v) {
                Some(l) if l.synced => { best = Some(l); break; }
                Some(l) if best.is_none() => best = Some(l),
                _ => {}
            }
        }
    }
    if let Some(l) = &best { crate::settings::save(&name, &Some(l)); }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lrc() {
        let l = parse_lrc("[ar:Someone]\n[00:12.50]First light\n[00:15.2][01:15.200]Again\n[00:20]\nno stamp\n[99:x]bad");
        assert_eq!(l, vec![(12500, "First light".into()), (15200, "Again".into()), (20000, "".into()), (75200, "Again".into())]);
        assert_eq!(line_at(&l, 0), -1);
        assert_eq!(line_at(&l, 12500), 0);
        assert_eq!(line_at(&l, 74000), 2);
        assert_eq!(line_at(&l, 999999), 3);
        assert_eq!(line_at(&[], 5), -1);
    }
    #[test]
    fn titles() {
        assert_eq!(plain_title("Slow Tide - Remastered 2011"), "Slow Tide");
        assert_eq!(plain_title("Slow Tide (feat. Mara)"), "Slow Tide");
        assert_eq!(plain_title(" - "), "-");
    }
}
