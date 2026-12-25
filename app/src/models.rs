//! List models that hold plain data and hand out pictures as they arrive. A row asks for its
//! cover only when the UI first draws it, so long libraries cost nothing until scrolled to.
use crate::art::{Art, Turn, Want};
use crate::spotify::{Item, Song};
use crate::{Card, Row, Track};
use slint::{Image, Model, ModelNotify, ModelRc, ModelTracker, VecModel};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

// In pixels of the panel, exactly as large as the screens draw them.
pub const CARD: u32 = 165;
pub const COVER: u32 = 300;
pub const DETAIL: u32 = 155;
pub const SMALL: u32 = 60;
pub const RESULT: u32 = 60;
pub const ACROSS: usize = 3;

trait Redraw { fn redraw(&self, row: usize); }
thread_local! {
    static LIVE: RefCell<HashMap<u64, Weak<dyn Redraw>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}
fn register(m: Weak<dyn Redraw>) -> u64 {
    let id = NEXT.with(|n| { let v = n.get(); n.set(v + 1); v });
    LIVE.with(|l| { let mut l = l.borrow_mut(); l.retain(|_, w| w.strong_count() > 0); l.insert(id, m); });
    id
}
/// The picture if it is in memory; otherwise asks for it and redraws the row when it lands.
fn picture(art: &Art, turn: Turn, id: u64, row: usize, w: Want) -> Option<Image> {
    if w.url.is_empty() { return None; }
    if let Some(p) = art.cached(&w) { return Some(named(&w, p)); }
    art.load(w, turn, move |_| { let _ = slint::invoke_from_event_loop(move || land(id, row)); });
    None
}

/// A picture with a name of its own, so that every place that shows it shares one copy on the graphics
/// chip. Slint copies an unnamed one again for each.
fn named(w: &Want, p: crate::art::Pixels) -> Image {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    w.hash(&mut h);
    // Slint names built-in pictures by their address; the top bit is never set in one
    let name = h.finish() as usize | 1 << (usize::BITS - 1);
    i_slint_core::ImageInner::EmbeddedImage { cache_key: i_slint_core::graphics::ImageCacheKey::EmbeddedData(name), buffer: i_slint_core::graphics::SharedImageBuffer::RGBA8(p) }.into()
}

thread_local! { static LANDED: RefCell<(VecDeque<(u64, usize)>, slint::Timer)> = RefCell::default(); }
/// Covers often arrive together. They go on screen one a frame, since each has to be copied to the
/// graphics chip while a frame is drawn.
fn land(id: u64, row: usize) {
    LANDED.with(|l| {
        let mut l = l.borrow_mut();
        if !l.0.contains(&(id, row)) { l.0.push_back((id, row)); }
        if !l.1.running() {
            l.1.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(16), || {
                while let Some((id, row)) = LANDED.with(|l| l.borrow_mut().0.pop_front()) {
                    if let Some(m) = LIVE.with(|l| l.borrow().get(&id).and_then(Weak::upgrade)) { m.redraw(row); return; }
                }
                LANDED.with(|l| l.borrow().1.stop());
            });
        }
    });
}

pub fn card(i: &Item, img: Option<Image>) -> Card {
    Card { uri: i.uri.as_str().into(), title: i.title.as_str().into(), sub: i.sub.as_str().into(), has_art: img.is_some(), art: img.unwrap_or_default(), round: i.kind() == "artist" }
}
pub fn want(i: &Item, size: u32) -> Want { Want { url: if size <= SMALL && !i.art_small.is_empty() { i.art_small.clone() } else { i.art.clone() }, size, round: i.kind() == "artist" } }

pub struct Cards { id: u64, art: Art, size: u32, pub items: RefCell<Vec<Item>>, notify: ModelNotify }
impl Cards {
    pub fn new(art: &Art, size: u32, items: Vec<Item>) -> Rc<Self> {
        Rc::new_cyclic(|w: &Weak<Self>| Self { id: register(w.clone()), art: art.clone(), size, items: RefCell::new(items), notify: ModelNotify::default() })
    }
}
impl Redraw for Cards { fn redraw(&self, r: usize) { self.notify.row_changed(r); } }
impl Model for Cards {
    type Data = Card;
    fn row_count(&self) -> usize { self.items.borrow().len() }
    fn row_data(&self, r: usize) -> Option<Card> { self.items.borrow().get(r).map(|i| card(i, picture(&self.art, Turn::Waiting, self.id, r, want(i, self.size)))) }
    fn model_tracker(&self) -> &dyn ModelTracker { &self.notify }
    fn as_any(&self) -> &dyn Any { self }
}

/// The library grid, three covers to a row.
pub struct Grid { id: u64, art: Art, pub items: RefCell<Vec<Item>>, notify: ModelNotify }
impl Grid {
    pub fn new(art: &Art, items: Vec<Item>) -> Rc<Self> {
        Rc::new_cyclic(|w: &Weak<Self>| Self { id: register(w.clone()), art: art.clone(), items: RefCell::new(items), notify: ModelNotify::default() })
    }
    pub fn extend(&self, more: Vec<Item>) {
        let before = self.row_count();
        let part = self.items.borrow().len() % ACROSS != 0;
        self.items.borrow_mut().extend(more);
        if part { self.notify.row_changed(before - 1); }
        let after = self.row_count();
        if after > before { self.notify.row_added(before, after - before); }
    }
}
impl Redraw for Grid { fn redraw(&self, r: usize) { self.notify.row_changed(r); } }
impl Model for Grid {
    type Data = Row;
    fn row_count(&self) -> usize { self.items.borrow().len().div_ceil(ACROSS) }
    fn row_data(&self, r: usize) -> Option<Row> {
        let g = self.items.borrow();
        if r * ACROSS >= g.len() { return None; }
        let v: Vec<Card> = g[r * ACROSS..((r + 1) * ACROSS).min(g.len())].iter().map(|i| card(i, picture(&self.art, Turn::Scrolled, self.id, r, want(i, CARD)))).collect();
        Some(Row { cards: ModelRc::new(VecModel::from(v)) })
    }
    fn model_tracker(&self) -> &dyn ModelTracker { &self.notify }
    fn as_any(&self) -> &dyn Any { self }
}

pub struct Songs { id: u64, art: Art, pub show_art: bool, pub items: RefCell<Vec<Song>>, current: RefCell<String>, notify: ModelNotify }
impl Songs {
    pub fn new(art: &Art, show_art: bool, items: Vec<Song>, current: &str) -> Rc<Self> {
        Rc::new_cyclic(|w: &Weak<Self>| Self { id: register(w.clone()), art: art.clone(), show_art, items: RefCell::new(items), current: RefCell::new(current.into()), notify: ModelNotify::default() })
    }
    pub fn extend(&self, more: Vec<Song>) {
        let (at, n) = (self.items.borrow().len(), more.len());
        self.items.borrow_mut().extend(more);
        if n > 0 { self.notify.row_added(at, n); }
    }
    pub fn set_current(&self, uri: &str) {
        let old = self.current.replace(uri.into());
        if old == uri { return; }
        let rows: Vec<usize> = self.items.borrow().iter().enumerate().filter(|(_, s)| s.uri == old || s.uri == uri).map(|(i, _)| i).collect();
        for r in rows { self.notify.row_changed(r); }
    }
}
impl Redraw for Songs { fn redraw(&self, r: usize) { self.notify.row_changed(r); } }
impl Model for Songs {
    type Data = Track;
    fn row_count(&self) -> usize { self.items.borrow().len() }
    fn row_data(&self, r: usize) -> Option<Track> {
        self.items.borrow().get(r).map(|s| {
            let url = if s.art_small.is_empty() { &s.art } else { &s.art_small };
            let img = if self.show_art { picture(&self.art, Turn::Scrolled, self.id, r, Want { url: url.clone(), size: SMALL, round: false }) } else { None };
            Track {
                uri: s.uri.as_str().into(), title: s.title.as_str().into(), artist: s.artist.as_str().into(),
                time: if s.ms > 0 { clock(s.ms).into() } else { Default::default() },
                has_art: img.is_some(), art: img.unwrap_or_default(), current: !s.uri.is_empty() && *self.current.borrow() == s.uri,
            }
        })
    }
    fn model_tracker(&self) -> &dyn ModelTracker { &self.notify }
    fn as_any(&self) -> &dyn Any { self }
}

pub fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn items(n: usize) -> Vec<Item> { (0..n).map(|i| Item { uri: format!("spotify:album:{i}"), title: i.to_string(), ..Default::default() }).collect() }
    #[test]
    fn grid_rows() {
        let g = Grid::new(&Art::new(), items(5));
        assert_eq!(g.row_count(), 2);
        assert_eq!(g.row_data(1).unwrap().cards.row_count(), 2);
        g.extend(items(2));
        assert_eq!((g.row_count(), g.row_data(2).unwrap().cards.row_count()), (3, 1));
        assert!(g.row_data(3).is_none());
    }
    #[test]
    fn times() { assert_eq!((clock(61_000), clock(3_725_000)), ("1:01".into(), "1:02:05".into())); }
    #[test]
    fn marks_the_current_song() {
        let s = Songs::new(&Art::new(), false, (0..3).map(|i| Song { uri: format!("t{i}"), ..Default::default() }).collect(), "t1");
        assert!(s.row_data(1).unwrap().current);
        s.set_current("t2");
        assert!(!s.row_data(1).unwrap().current && s.row_data(2).unwrap().current);
    }
}
