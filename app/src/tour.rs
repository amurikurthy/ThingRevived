//! Goes through every screen the way a person does, with a finger that isn't there, and says how each was
//! drawn. `touch /run/thingrevived/tour` on the Car Thing starts it (docs/USB.md), and what it finds goes to
//! the log. With the word `all` in that file it goes through once at every size. BENCH=1 tests/app.sh takes the same steps on a computer, against stand-in services.
use crate::touch::{tick as clock, Glass};
use crate::{app, models, perf, App, MainWindow, Page, Sheet};
use i_slint_core::input::TouchPhase;
use slint::{ComponentHandle, Global, LogicalPosition, Model, Timer, TimerMode};
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub enum Do {
    Go(Page), Back, Player, Shelves(bool), Songs, Lyrics, Queue, Quick(bool), Keyboard, Still,
    /// types a word, eight keys a second
    Word,
    /// the same finger gliding from letter to letter
    Glide,
    /// the cursor pulled through the text and back
    Cursor,
    /// opens the first card of this kind
    Open(&'static str),
    /// from and to, as parts of the screen: a finger that takes a fifth of a second and lets go while moving
    Swipe((f32, f32), (f32, f32)),
    /// one that stays on the glass and takes this long, there and back again if so
    Slow((f32, f32), (f32, f32), u32, bool),
    /// three quick flings after each other, so that everything flies past
    Fling((f32, f32), (f32, f32)),
}
use Do::*;
/// What is done, for how long it is watched (ms), and whether it counts. The others only lead there.
pub const STEPS: &[(&str, Do, u64, bool)] = &[
    ("", Go(Page::Home), 600, false), ("", Shelves(true), 1500, false), ("", Fling((0.5, 0.25), (0.5, 0.75)), 1500, false),
    ("Home down", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("Home up", Swipe((0.5, 0.3), (0.5, 0.8)), 900, true),
    ("a shelf sideways", Swipe((0.8, 0.35), (0.2, 0.42)), 900, true), ("and back", Swipe((0.2, 0.35), (0.8, 0.3)), 900, true),
    ("a shelf, slowly", Slow((0.95, 0.35), (0.15, 0.38), 1600, false), 2000, true), ("a shelf, there and back", Slow((0.9, 0.35), (0.2, 0.35), 1600, true), 2000, true), ("a shelf, flung", Fling((0.9, 0.35), (0.3, 0.35)), 1800, true), ("flung back", Fling((0.3, 0.35), (0.9, 0.35)), 1800, true),
    ("Home, slowly", Slow((0.5, 0.8), (0.5, 0.15), 1600, false), 2000, true), ("Home, flung", Fling((0.5, 0.75), (0.5, 0.25)), 1500, true), ("Home, flung up", Fling((0.5, 0.25), (0.5, 0.75)), 1500, true),
    ("to the player", Player, 500, true), ("the player", Still, 1500, true), ("back to Home", Back, 500, true),
    ("to the player again", Player, 500, true), ("to the lyrics", Lyrics, 700, true), ("the lyrics", Still, 1500, true),
    ("lyrics by hand", Swipe((0.4, 0.8), (0.4, 0.3)), 900, true), ("back to the player", Back, 500, true),
    ("the queue", Queue, 500, true), ("", Songs, 900, false), ("the queue down", Swipe((0.6, 0.8), (0.6, 0.3)), 900, true), ("the queue, slowly", Slow((0.6, 0.9), (0.6, 0.25), 1600, true), 2000, true), ("the queue, flung", Fling((0.6, 0.85), (0.6, 0.35)), 1800, true), ("", Back, 500, false), ("", Back, 500, false),
    ("to the Library", Go(Page::Library), 400, true), ("the Library down", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("further", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("and up", Swipe((0.5, 0.35), (0.5, 0.8)), 900, true),
    ("the Library, slowly", Slow((0.5, 0.8), (0.5, 0.2), 1600, true), 2000, true), ("the Library, flung", Fling((0.5, 0.75), (0.5, 0.25)), 1800, true), ("flung up", Fling((0.5, 0.25), (0.5, 0.75)), 1800, true),
    ("a playlist", Open("playlist"), 700, true), ("", Still, 1200, false), ("its songs", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("its songs, slowly", Slow((0.5, 0.8), (0.5, 0.2), 1600, true), 2000, true), ("its songs, flung", Fling((0.5, 0.75), (0.5, 0.25)), 1800, true), ("back to the Library", Back, 400, true),
    ("an album", Open("album"), 700, true), ("", Still, 1200, false), ("album songs", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("", Back, 400, false),
    ("to Search, with its keyboard", Go(Page::Search), 500, true), ("typing", Word, 1000, true), ("", Still, 1500, false), ("a word in one swipe", Glide, 1200, true), ("the cursor, pulled", Cursor, 1000, true), ("", Still, 900, false), ("the keyboard goes", Back, 400, true), ("results", Swipe((0.5, 0.7), (0.5, 0.3)), 900, true), ("results, slowly", Slow((0.5, 0.7), (0.5, 0.25), 1200, true), 1600, true), ("it comes", Keyboard, 400, true),
    ("to the notifications", Go(Page::Notes), 400, true), ("to Weather", Go(Page::Weather), 400, true), ("to Settings", Go(Page::Settings), 400, true), ("", Fling((0.4, 0.25), (0.4, 0.75)), 1200, false), ("settings down", Swipe((0.4, 0.75), (0.4, 0.2)), 900, true),
    ("quick settings", Quick(true), 400, true), ("and away", Quick(false), 400, true),
    ("home again", Go(Page::Home), 500, true), ("", Shelves(false), 300, false),
];

/// Starts a step. A swipe goes on in `drag`.
pub fn begin(w: &MainWindow, d: Do) {
    let a = App::get(w);
    match d {
        Go(p) => a.invoke_go(p), Back => a.invoke_back(), Player => a.set_player_open(true), Lyrics => a.invoke_open_lyrics(), Queue => a.invoke_open_sheet(Sheet::Queue),
        Quick(on) => a.invoke_quick_open(on), Keyboard => a.invoke_type_here(), Shelves(on) => app::ui(move |s| s.tour_shelves(on)), Songs => app::ui(|s| s.tour_queue()),
        Still | Swipe(..) | Slow(..) | Fling(..) | Word | Glide | Cursor => {}
        Open(kind) => {
            let start = format!("spotify:{kind}:");
            let u = a.get_shelves().iter().flat_map(|s| s.cards.iter().collect::<Vec<_>>()).map(|c| c.uri).find(|u| u.starts_with(&start));
            if let Some(u) = u { a.invoke_open_card(u); }
        }
    }
}
/// A finger: one that takes a fifth of a second and lets go while moving, or one that types.
pub struct Drag { what: Do, glass: Glass, from: (f32, f32), to: (f32, f32), up: bool, keys: usize, long: f32, turn: bool, again: u32 }
/// l, o, v, e, and then a mistake that is taken back
const WORD: [(f32, f32); 8] = [(9.0, 1.5), (8.5, 0.5), (5.0, 2.5), (2.5, 0.5), (2.5, 0.5), (4.5, 0.5), (9.3, 2.5), (9.3, 2.5)];
impl Drag {
    pub fn new(w: &MainWindow, d: Do) -> Option<Self> {
        if matches!(d, Word | Glide | Cursor) { return Some(Self { what: d, glass: Glass::default(), from: (0.0, 0.0), to: (0.0, 0.0), up: false, keys: 1, long: 0.0, turn: false, again: 0 }); }
        let (a, b, long, turn, again) = match d { Swipe(a, b) => (a, b, 200.0, false, 0), Slow(a, b, ms, turn) => (a, b, ms as f32, turn, 0), Fling(a, b) => (a, b, 110.0, false, 2), _ => return None };
        let (x, y) = models::window();
        let (from, to) = ((a.0 * x, a.1 * y), (b.0 * x, b.1 * y));
        let mut d = Self { what: d, glass: Glass::default(), from, to, up: false, keys: 0, long, turn, again };
        d.press(w);
        Some(d)
    }
    /// `ms` since it began
    pub fn at(&mut self, w: &MainWindow, ms: f32) {
        if self.keys > 0 {
            if let Glide = self.what {
                // summer, in seven tenths of a second
                let k = [(2.0, 1.5), (6.5, 0.5), (8.0, 2.5), (8.0, 2.5), (2.5, 0.5), (3.5, 0.5)];
                let at = (ms / 140.0).min(5.0);
                let (i, f) = ((at as usize).min(4), at - (at as usize).min(4) as f32);
                if !self.up { App::get(w).invoke_key_touch(if self.keys == 1 { 0 } else if at == 5.0 { 2 } else { 1 }, k[i].0 + (k[i + 1].0 - k[i].0) * f, k[i].1 + (k[i + 1].1 - k[i].1) * f); }
                (self.keys, self.up) = (2, at == 5.0);
                return;
            }
            if let Cursor = self.what { App::get(w).invoke_cursor_to((90.0 - (ms / 450.0 - 1.0).abs() * 90.0).max(0.0)); return; }
            // each key is down for 60 ms of its 125
            let n = (ms / 62.5) as usize + 1;
            for i in self.keys..n.min(WORD.len() * 2 + 1) {
                let (x, y) = WORD[(i - 1) / 2];
                perf::input();
                App::get(w).invoke_key_touch(if i % 2 == 1 { 0 } else { 2 }, x, y);
            }
            self.keys = n.max(self.keys);
            return;
        }
        // the next fling starts a fifth of a second after the last
        let ms = if self.again > 0 || self.long == 110.0 {
            let n = (ms / 310.0) as u32;
            if self.up && n > 2 - self.again && self.again > 0 { self.again -= 1; self.press(w); }
            ms - 310.0 * (2 - self.again) as f32
        } else { ms };
        if self.up { return; }
        let mut k = (ms / self.long).clamp(0.0, 1.0);
        let done = k == 1.0;
        if self.turn { k = 1.0 - (2.0 * k - 1.0).abs(); }
        self.glass.event(w.window(), 0, TouchPhase::Moved, LogicalPosition::new(self.from.0 + (self.to.0 - self.from.0) * k, self.from.1 + (self.to.1 - self.from.1) * k), clock());
        self.up = done;
        if self.up { self.glass.event(w.window(), 0, TouchPhase::Ended, LogicalPosition::default(), clock()); }
    }
    fn press(&mut self, w: &MainWindow) {
        self.up = false;
        self.glass.event(w.window(), 0, TouchPhase::Started, LogicalPosition::new(self.from.0, self.from.1), clock());
    }
}

struct Tour { step: usize, since: Instant, drag: Option<Drag>, late: u32, counted: u32, sizes: Vec<usize>, was: usize }
thread_local! { static ON: RefCell<Option<(Tour, Timer)>> = const { RefCell::new(None) }; }
pub fn start(w: slint::Weak<MainWindow>, all: bool, size: usize) {
    if ON.with(|o| o.borrow().is_some()) { return; }
    let t = Timer::default();
    // about as often as the touch panel tells of a finger
    t.start(TimerMode::Repeated, Duration::from_millis(8), move || if let Some(w) = w.upgrade() { tick(&w) });
    ON.with(|o| *o.borrow_mut() = Some((Tour { step: usize::MAX, since: Instant::now(), drag: None, late: 0, counted: 0, sizes: if all { (0..models::SCALES.len()).rev().collect() } else { vec![size] }, was: size }, t)));
}
fn tick(w: &MainWindow) {
    // what is started here may come back here, so nothing stays borrowed meanwhile
    let Some((mut t, timer)) = ON.with(|o| o.borrow_mut().take()) else { return };
    let ms = t.since.elapsed().as_millis() as u64;
    if t.step == usize::MAX || ms >= STEPS[t.step].2 {
        let r = perf::take();
        if let Some((name, _, _, true)) = STEPS.get(t.step) {
            if r.moving { t.late += r.late; t.counted += 1; }
            eprintln!("tour: {name:28} {}   {}   GPU {}", r.rate(), r.cost(), if r.software { "none" } else { "yes" });
        }
        t.step = t.step.wrapping_add(1);
        t.since = Instant::now();
        if t.step == 0 || t.step == STEPS.len() {
            if let Some(n) = t.sizes.pop() {
                t.step = 0;
                app::ui(move |s| s.try_size(n));
                eprintln!("tour: size {}, {} MB", models::SCALES[n].0, perf::memory_mb());
            }
        }
        let Some(s) = STEPS.get(t.step) else {
            let m = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
            let mb = |k: &str| m.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024;
            let was = t.was;
            app::ui(move |s| s.try_size(was));
            eprintln!("tour: done, {} late in {} steps that moved. Memory {} MB now, {} MB of it our own, {} MB at most", t.late, t.counted, mb("VmRSS:"), mb("RssAnon:"), mb("VmHWM:"));
            return;
        };
        app::ui(|s| s.touched());
        begin(w, s.1);
        t.drag = Drag::new(w, s.1);
    } else if let Some(d) = &mut t.drag { d.at(w, ms as f32); }
    ON.with(|o| *o.borrow_mut() = Some((t, timer)));
}
