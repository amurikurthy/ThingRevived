//! Typing a word by gliding over its letters.
//!
//! The finger's way is laid over the way that each word would take from key to key, and the word whose way is
//! nearest wins. Common words, and words from the person's own music, win when it is close. The words are from
//! SCOWL (NOTICE.md), in four groups from the most common to the rare.
use flate2::read::GzDecoder;
use std::io::Read;

type At = (f32, f32);
/// The middle of a letter's key, in keys and rows.
fn key(c: char) -> Option<At> {
    for (row, (from, set)) in [(0.5, "qwertyuiop"), (1.0, "asdfghjkl"), (2.0, "zxcvbnm")].into_iter().enumerate() {
        if let Some(i) = set.find(c) { return Some((from + i as f32, row as f32 + 0.5)); }
    }
    None
}
fn apart(a: At, b: At) -> f32 { (a.0 - b.0).hypot(a.1 - b.1) }
fn length(p: &[At]) -> f32 { p.windows(2).map(|w| apart(w[0], w[1])).sum() }

/// Words that nobody wants to see offered by surprise. They can still be typed.
const RUDE: &[&str] = &["pussy", "pussies", "porno", "porn", "cunt", "cunts", "cock", "cocks", "dick", "dicks", "slut", "sluts", "whore", "whores", "rape", "rapes", "raped", "nigger", "niggers", "nigga", "niggas", "faggot", "faggots", "fag", "fags", "spic", "spics", "chink", "chinks", "kike", "kikes", "tits", "tit", "penis", "vagina", "anus", "cum", "fuck", "fucks", "fucked", "fucking", "shit", "shits", "bitch", "bitches", "retard", "retards"];
const POINTS: usize = 24;
/// The same way in evenly spaced points.
fn even(p: &[At]) -> [At; POINTS] {
    let mut out = [p[0]; POINTS];
    let step = length(p) / (POINTS - 1) as f32;
    if step <= 0.0 { return out; }
    let (mut i, mut gone, mut at) = (1, 0.0, p[0]);
    for o in out.iter_mut().skip(1) {
        let mut want = step;
        while i < p.len() {
            let d = apart(at, p[i]);
            if d >= want - gone { let k = if d > 0.0 { (want - gone) / d } else { 0.0 }; at = (at.0 + (p[i].0 - at.0) * k, at.1 + (p[i].1 - at.1) * k); gone = 0.0; want = 0.0; break; }
            gone += d; at = p[i]; i += 1;
        }
        if want > 0.0 { at = p[p.len() - 1]; gone = 0.0; }
        *o = at;
    }
    out
}

/// A word, how rare it is, and its first and last key and the length of its way, to rule most of them out quickly.
struct Word { text: Box<str>, rare: f32, from: At, to: At, long: f32 }
fn word(text: &str, rare: f32) -> Option<Word> {
    let way = way(text)?;
    Some(Word { text: text.into(), rare, from: way[0], to: way[way.len() - 1], long: length(&way) })
}
fn way(text: &str) -> Option<Vec<At>> {
    let mut v: Vec<At> = Vec::with_capacity(text.len());
    for c in text.chars() { let k = key(c)?; if v.last() != Some(&k) { v.push(k); } }
    (!v.is_empty()).then_some(v)
}

pub struct Words { all: Vec<Word> }
impl Words {
    /// `own` is text with names in it: songs, artists, playlists.
    pub fn new<'a>(own: impl Iterator<Item = &'a str>) -> Self {
        let mut t = String::new();
        let _ = GzDecoder::new(&include_bytes!("words.gz")[..]).read_to_string(&mut t);
        let mut mine = std::collections::HashSet::new();
        for w in own.flat_map(|s| s.split(|c: char| !c.is_alphabetic() && c != '\'')) {
            let w: String = w.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
            if (2..=16).contains(&w.len()) { mine.insert(w); }
        }
        let mut all: Vec<Word> = mine.iter().filter_map(|w| word(w, 0.0)).collect();
        for (i, group) in t.split("\n\n").enumerate() { all.extend(group.lines().filter(|w| !mine.contains(*w) && !RUDE.contains(w)).filter_map(|w| word(w, [0.0, 0.1, 0.22, 0.45][i.min(3)]))); }
        Self { all }
    }
    /// The likeliest words first.
    pub fn read(&self, finger: &[At]) -> Vec<String> {
        if finger.len() < 2 { return vec![]; }
        let (from, to, long) = (finger[0], finger[finger.len() - 1], length(finger));
        let mine = even(finger);
        let places = between(finger);
        let mut best: Vec<(f32, &Word)> = vec![];
        for w in &self.all {
            let ends = apart(w.from, from) + apart(w.to, to);
            if ends > 2.4 || w.long > long * 1.35 + 1.2 || w.long < long * 0.6 - 1.2 { continue; }
            let Some(p) = way(&w.text) else { continue };
            let theirs = even(&p);
            let limit = if best.len() == MANY { best[MANY - 1].0 } else { f32::MAX };
            let mut far = w.rare + ends * 0.25;
            for (a, b) in mine.iter().zip(&theirs) { far += apart(*a, *b) * 2.0 / POINTS as f32; if far > limit { break; } }
            if far < limit { let i = best.partition_point(|b| b.0 <= far); best.insert(i, (far, w)); best.truncate(MANY); }
        }
        // the letters, in their order, against the places where the finger was
        for b in &mut best { b.0 += 0.5 * in_order(&way(&b.1.text).unwrap_or_default(), &places); }
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        best.truncate(4);
        best.into_iter().filter(|b| b.0 < best_limit(long)).map(|b| b.1.text.to_string()).collect()
    }
}
/// How many words are looked at more closely.
const MANY: usize = 40;
/// The finger's way with no more than a fifth of a key from point to point.
fn between(p: &[At]) -> Vec<At> {
    let mut v = vec![p[0]];
    for w in p.windows(2) { let n = (apart(w[0], w[1]) / 0.2).ceil() as usize; for i in 1..=n { let k = i as f32 / n as f32; v.push((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k)); } }
    v
}
/// How far the finger stayed from the letters at the best, on average, passing them in their order.
fn in_order(letters: &[At], places: &[At]) -> f32 {
    if letters.is_empty() { return f32::MAX; }
    let mut row = vec![0.0f32; places.len()];
    for l in letters {
        let mut least = f32::MAX;
        for (r, p) in row.iter_mut().zip(places) { least = least.min(*r + apart(*l, *p).powi(2)); *r = least; }
    }
    (row[places.len() - 1] / letters.len() as f32).sqrt()
}
/// A way that fits no word at all gives none.
fn best_limit(_long: f32) -> f32 { 3.2 }

#[cfg(test)]
mod tests {
    use super::*;
    /// A finger that cuts corners and misses keys by a little, as a real one does.
    fn finger(w: &str, seed: u32) -> Vec<At> {
        let mut r = seed.wrapping_mul(2_654_435_761).wrapping_add(w.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)));
        let mut next = || { r ^= r << 13; r ^= r >> 17; r ^= r << 5; (r % 1000) as f32 / 1000.0 - 0.5 };
        let p: Vec<At> = way(w).unwrap().into_iter().map(|p| (p.0 + next() * 0.7, p.1 + next() * 0.6)).collect();
        let mut out = vec![p[0]];
        for s in p.windows(2) { for i in 1..=8 { let k = i as f32 / 8.0; out.push((s[0].0 + (s[1].0 - s[0].0) * k, s[0].1 + (s[1].1 - s[0].1) * k)); } }
        // smoothed, so that the corners are cut
        (0..out.len()).map(|i| { let (a, b) = (i.saturating_sub(2), (i + 2).min(out.len() - 1)); let n = (b - a + 1) as f32; if i == 0 || i == out.len() - 1 { out[i] } else { (out[a..=b].iter().map(|p| p.0).sum::<f32>() / n, out[a..=b].iter().map(|p| p.1).sum::<f32>() / n) } }).collect()
    }
    #[test]
    fn reads_words() {
        let w = Words::new(["Fleetwood Mac", "Beyoncé", "Tame Impala", "Khruangbin"].into_iter());
        let common = "love music time dance night summer heart world party happy rain piano guitar jazz rock country blue little dream home morning road golden river light fire forever baby street river song playlist workout chill focus drive fleetwood impala khruangbin tame yesterday tomorrow hello thunder believer shape perfect stay sunflower circles memories";
        let (mut first, mut shown, mut all) = (0, 0, 0);
        for c in common.split(' ') { for s in 1..=10 { let r = w.read(&finger(c, s)); all += 1; first += (r.first().map(String::as_str) == Some(c)) as i32; shown += r.iter().any(|x| x == c) as i32; } }
        println!("{first} first, {shown} shown, of {all}");
        assert!(first * 100 >= all * 82 && shown * 100 >= all * 95, "{first} first, {shown} shown, of {all}");
    }
    #[test]
    fn nonsense_and_taps_are_no_words() {
        let w = Words::new(std::iter::empty());
        assert!(w.read(&[(3.0, 0.5)]).is_empty());
        assert!(w.read(&[(0.5, 0.5), (9.5, 0.5), (0.5, 2.5), (9.5, 2.5), (0.5, 0.5), (9.5, 0.5), (0.5, 2.5)]).is_empty());
    }
    #[test]
    fn quick_enough() {
        let w = Words::new(std::iter::empty());
        let (f, t) = (finger("something", 3), std::time::Instant::now());
        for _ in 0..20 { w.read(&f); }
        println!("{:?} for one word, of {}", t.elapsed() / 20, w.all.len());
    }
}
