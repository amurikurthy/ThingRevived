//! The keyboard: which keys there are, where, and what a finger or the knob means by them.
//!
//! It is laid out as on an Android phone. Ten letters, then nine half a key further in, then seven between
//! Shift and Delete. A press counts for the nearest key and when it is let go, so it may slip on the way.
use crate::Cap;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Shift { #[default] Off, Once, Locked }
#[derive(Clone, Debug, PartialEq)]
pub enum Do { Type(String), Back, Go, Again, Listen }

#[derive(Default)]
pub struct Keys { pub shift: Shift, symbols: bool }

const LETTERS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
const SYMBOLS: [&str; 3] = ["1234567890", "@#$%&-+()", "*\"':;!?"];
/// What a letter gives when it is held.
const HELD: [&str; 3] = ["1234567890", "@#$%&-+()", "*\"':;!?"];

impl Keys {
    pub fn caps(&self) -> Vec<Cap> {
        let mut v = Vec::with_capacity(33);
        let cap = |label: String, hint: String, kind: &str, x: f32, w: f32, row: i32| Cap { label: label.into(), hint: hint.into(), kind: kind.into(), x, w, row };
        for row in 0..3 {
            if row == 2 { v.push(cap(if self.symbols { "=" } else { "" }.into(), String::new(), if self.symbols { "symbols" } else { "shift" }, 0.0, 1.5, 2)); }
            let from = [0.0, 0.5, 1.5][row];
            let set = if self.symbols { SYMBOLS } else { LETTERS }[row];
            for (i, c) in set.chars().enumerate() {
                let label = if self.shift != Shift::Off { c.to_uppercase().to_string() } else { c.to_string() };
                let hint = if self.symbols { String::new() } else { HELD[row].chars().nth(i).map(String::from).unwrap_or_default() };
                v.push(cap(label, hint, "", from + i as f32, 1.0, row as i32));
            }
            if row == 2 { v.push(cap(String::new(), String::new(), "back", 8.5, 1.5, 2)); }
        }
        v.push(cap(if self.symbols { "ABC" } else { "?123" }.into(), String::new(), "symbols", 0.0, 1.5, 3));
        // the microphone is where a comma would be, which comes when it is held
        v.push(if self.symbols { cap(",".into(), String::new(), "", 1.5, 1.0, 3) } else { cap(String::new(), ",".into(), "mic", 1.5, 1.0, 3) });
        v.push(cap("English".into(), String::new(), "space", 2.5, 5.0, 3));
        v.push(cap(".".into(), String::new(), "", 7.5, 1.0, 3));
        v.push(cap(String::new(), String::new(), "go", 8.5, 1.5, 3));
        v
    }
    /// The key nearest to a place, given in keys and rows.
    pub fn at(caps: &[Cap], x: f32, y: f32) -> usize {
        let row = (y.floor() as i32).clamp(0, 3);
        let off = |c: &Cap| (c.x - x).max(x - (c.x + c.w)).max(0.0);
        caps.iter().enumerate().filter(|(_, c)| c.row == row).min_by(|a, b| off(a.1).total_cmp(&off(b.1))).map_or(0, |(i, _)| i)
    }
    /// `held` for a press that lasted.
    pub fn press(&mut self, c: &Cap, held: bool) -> Do {
        match c.kind.as_str() {
            "shift" => { self.shift = match self.shift { Shift::Off if held => Shift::Locked, Shift::Off => Shift::Once, Shift::Once => Shift::Locked, Shift::Locked => Shift::Off }; Do::Again }
            "symbols" if c.label == "=" => Do::Type("=".into()),
            "symbols" => { self.symbols = !self.symbols; self.shift = Shift::Off; Do::Again }
            "back" => Do::Back,
            "go" => Do::Go,
            "mic" if !held => Do::Listen,
            "space" => { self.symbols = false; Do::Type(" ".into()) }
            _ => {
                if self.shift == Shift::Once { self.shift = Shift::Off; }
                Do::Type(if held && !c.hint.is_empty() { &c.hint } else { &c.label }.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find(v: &[Cap], l: &str) -> usize { v.iter().position(|c| c.label == l).unwrap() }
    #[test]
    fn staggered_and_full() {
        let v = Keys::default().caps();
        assert_eq!(v.len(), 33);
        for row in 0..4 {
            let r: Vec<&Cap> = v.iter().filter(|c| c.row == row).collect();
            assert!(r.windows(2).all(|p| p[0].x + p[0].w == p[1].x), "row {row} has a gap");
            assert_eq!((r[0].x, r.last().unwrap().x + r.last().unwrap().w), if row == 1 { (0.5, 9.5) } else { (0.0, 10.0) });
        }
        assert_eq!(v[find(&v, "a")].x - v[find(&v, "q")].x, 0.5);
        assert_eq!(v[find(&v, "z")].x - v[find(&v, "a")].x, 1.0);
    }
    #[test]
    fn presses_beside_a_key_count() {
        let v = Keys::default().caps();
        let at = |x, y| v[Keys::at(&v, x, y)].label.to_string();
        assert_eq!((at(0.1, 1.5), at(9.9, 1.2), at(-0.3, 0.2), at(3.2, 0.9)), ("a".into(), "l".into(), "q".into(), "r".into()));
        assert_eq!(v[Keys::at(&v, 5.0, 9.0)].kind, "space");
    }
    #[test]
    fn shift_symbols_and_holding() {
        let mut k = Keys::default();
        let v = k.caps();
        let shift = v.iter().find(|c| c.kind == "shift").unwrap().clone();
        assert_eq!(k.press(&shift, false), Do::Again);
        let v = k.caps();
        assert_eq!(k.press(&v[find(&v, "Q")], false), Do::Type("Q".into()));
        assert_eq!(k.shift, Shift::Off);
        let v = k.caps();
        assert_eq!(k.press(&v[find(&v, "p")], true), Do::Type("0".into()));
        assert_eq!(k.press(&v[find(&v, "?123")], false), Do::Again);
        let v = k.caps();
        assert_eq!(k.press(&v[find(&v, "7")], false), Do::Type("7".into()));
        assert_eq!(k.press(v.iter().find(|c| c.kind == "space").unwrap(), false), Do::Type(" ".into()));
        assert_eq!(k.caps()[0].label, "q");
    }
}
