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
    // players write "feat.", "Feat." and "ft.". Only letters without accents change here, so places stay the same.
    let low = t.to_ascii_lowercase();
    let cuts = [" - ", " (feat", " [feat", " feat. ", " (ft", " [ft", " ft. ", " (with ", " [with ", " (remaster", " [remaster"];
    let end = cuts.iter().filter_map(|c| low.find(c)).filter(|i| *i > 0).min().unwrap_or(t.len());
    t[..end].trim()
}

pub fn key(s: &Song) -> String { format!("{}\u{1f}{}\u{1f}{}", s.artist, plain_title(&s.title), s.duration_ms / 2000) }

fn cache_name(s: &Song) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(key(s).as_bytes());
    format!("words-{}.json", h[..10].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

fn letters(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

/// The title up to the first " - " or bracket.
fn base(t: &str) -> &str { let end = [" - ", " (", " ["].iter().filter_map(|c| t.find(c)).filter(|i| *i > 0).min().unwrap_or(t.len()); &t[..end] }

/// "R3HAB Remix" in "Tequila - R3HAB Remix". Such a version has its own words or its own timing.
fn version(t: &str) -> Option<&str> {
    let rest = &t[base(t).len()..];
    let low = rest.to_lowercase();
    ["remix", "live", "acoustic", "sped up", "slowed", "demo", "instrumental", " mix"].iter().any(|w| low.contains(w)).then(|| rest.trim_matches(|c: char| !c.is_alphanumeric()))
}

/// The database guesses when it finds nothing better, so an answer has to name this song and artist.
fn fits(s: &Song, v: &Value) -> bool {
    let (Some(title), Some(artist)) = (v["trackName"].as_str().or(v["name"].as_str()), v["artistName"].as_str()) else { return false };
    let (a, b) = (letters(plain_title(&s.title)), letters(plain_title(title)));
    // titles without letters, such as "???", are compared as they are
    let same = if a.is_empty() || b.is_empty() { s.title.trim() == title.trim() } else { a == b || letters(&s.title) == letters(title) };
    let theirs = letters(artist);
    let who = s.artist.split([',', ';']).map(letters).any(|a| !a.is_empty() && !theirs.is_empty() && (theirs.contains(&a) || a.contains(&theirs)));
    who && match (version(&s.title), version(title)) {
        (None, None) => same,
        (Some(x), Some(y)) => { let (x, y) = (letters(x), letters(y)); letters(base(&s.title)) == letters(base(title)) && (x.contains(&y) || y.contains(&x)) }
        _ => false,
    }
}

/// Ok(None): the database has nothing. Err: could not ask, so try again later. `wanted` turns false
/// when another song is on, and then the rest of the asking is skipped.
pub fn fetch(s: &Song, wanted: &dyn Fn() -> bool) -> Result<Option<Lyrics>, String> {
    let name = cache_name(s);
    let cached: Option<Lyrics> = crate::settings::load(&name);
    if cached.is_some() { return Ok(cached); }
    let title = if version(&s.title).is_some() { &s.title } else { plain_title(&s.title) };
    let first_artist = s.artist.split([',', ';']).next().unwrap_or("").trim();
    let secs = i64::from(s.duration_ms / 1000);
    // the search answers from what the database holds; the exact question can take it many seconds,
    // because it may go and look elsewhere, so that one is asked last
    let with = serde_json::json!({ "title": title, "artist": first_artist, "album": s.album, "secs": secs });
    let (mut best, mut trouble) = (None, None);
    for (name, wait) in [("lyrics.search", 8), ("lyrics.get", 15)] {
        if !wanted() { return Err("another song is on".into()); }
        // the exact question needs all of it, and is turned down without
        if name == "lyrics.get" && (s.album.is_empty() || secs == 0) { continue; }
        let answer = match net::json(name, with.clone(), wait) { Ok(v) => v, Err(e) if e == "status 404" || e == "status 400" => continue, Err(e) => { trouble = Some(e); continue; } };
        // the same recording has the same length: within three seconds, closest first
        let mut hits: Vec<(i64, &Value)> = answer.as_array().map_or(std::slice::from_ref(&answer), |a| a).iter()
            .filter(|v| fits(s, v)).map(|v| ((v["duration"].as_f64().unwrap_or(0.0) as i64 - secs).abs(), v)).filter(|(d, _)| *d <= 3 || secs == 0).collect();
        hits.sort_by_key(|h| h.0);
        for l in hits.into_iter().filter_map(|h| from_json(h.1)) { if l.synced || best.is_none() { let done = l.synced; best = Some(l); if done { break; } } }
        if best.as_ref().is_some_and(|b| b.synced) { break; }
    }
    match (best, trouble) {
        (Some(l), t) => { if l.synced || t.is_none() { crate::settings::save(&name, &Some(&l)); } Ok(Some(l)) }
        (None, Some(e)) => Err(e),
        (None, None) => Ok(None),
    }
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
        for t in ["Slow Tide (feat. Mara)", "Slow Tide (Feat. Mara)", "Slow Tide [FEAT. Mara]", "Slow Tide ft. Mara", "Slow Tide (With Mara)"] { assert_eq!(plain_title(t), "Slow Tide"); }
        assert_eq!(plain_title("Éclair (Feat. Zoë)"), "Éclair");
        assert_eq!(plain_title(" - "), "-");
        assert_eq!(version("Slow Tide - Rook Remix"), Some("Rook Remix"));
        assert_eq!(version("Slow Tide - Remastered 2011"), None);
        assert_eq!(version("Live Wire"), None);
    }
    #[test]
    fn only_the_right_song() {
        let song = |t: &str, a: &str| Song { title: t.into(), artist: a.into(), ..Default::default() };
        let hit = |t: &str, a: &str| serde_json::json!({ "trackName": t, "artistName": a });
        let remix = song("Slow Tide - Rook Remix", "Ada + Fenn, Rook");
        assert!(fits(&remix, &hit("Slow Tide (Rook Remix)", "Ada + Fenn")));
        assert!(fits(&remix, &hit("Slow Tide - Rook Remix", "Rook")));
        assert!(!fits(&remix, &hit("Slow Tide", "Ada + Fenn")));
        assert!(!fits(&remix, &hit("Low Tide (Rook Remix)", "Ada + Fenn")));
        let plain = song("Slow Tide - Remastered 2011", "Ada Fenn");
        assert!(fits(&plain, &hit("Slow Tide", "Ada Fenn feat. Mara")));
        assert!(!fits(&plain, &hit("Slow Tide", "Someone Else")));
        assert!(!fits(&plain, &hit("Slow Tide (Live)", "Ada Fenn")));
        assert!(!fits(&plain, &serde_json::json!({})));
    }
}
