//! Goes through every screen the way a person does, with a finger that isn't there, and says how each was
//! drawn. `touch /run/thingrevived/tour` on the Car Thing starts it (docs/USB.md), and what it finds goes to
//! the log. BENCH=1 tests/app.sh takes the same steps on a computer, against stand-in services.
use crate::touch::Finger;
use crate::{app, models, perf, App, MainWindow, Page, Sheet};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Global, LogicalPosition, Model, Timer, TimerMode};
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub enum Do {
    Go(Page), Back, Player, Lyrics, Queue, Quick(bool), Keyboard, Word, Still,
    /// opens the first card of this kind
    Open(&'static str),
    /// from and to, as parts of the screen
    Swipe((f32, f32), (f32, f32)),
}
use Do::*;
/// What is done, for how long it is watched (ms), and whether it counts. The others only lead there.
pub const STEPS: &[(&str, Do, u64, bool)] = &[
    ("", Go(Page::Home), 600, false),
    ("Home down", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("Home up", Swipe((0.5, 0.3), (0.5, 0.8)), 900, true),
    ("a shelf sideways", Swipe((0.8, 0.35), (0.2, 0.42)), 900, true), ("and back", Swipe((0.2, 0.35), (0.8, 0.3)), 900, true),
    ("to the player", Player, 500, true), ("the player", Still, 1500, true), ("back to Home", Back, 500, true),
    ("to the player again", Player, 500, true), ("to the lyrics", Lyrics, 700, true), ("the lyrics", Still, 1500, true),
    ("lyrics by hand", Swipe((0.4, 0.8), (0.4, 0.3)), 900, true), ("back to the player", Back, 500, true),
    ("the queue", Queue, 500, true), ("the queue down", Swipe((0.6, 0.8), (0.6, 0.3)), 900, true), ("", Back, 500, false), ("", Back, 500, false),
    ("to the Library", Go(Page::Library), 400, true), ("the Library down", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("further", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("and up", Swipe((0.5, 0.35), (0.5, 0.8)), 900, true),
    ("a playlist", Open("playlist"), 700, true), ("", Still, 1200, false), ("its songs", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("back to the Library", Back, 400, true),
    ("an album", Open("album"), 700, true), ("", Still, 1200, false), ("album songs", Swipe((0.5, 0.75), (0.5, 0.2)), 900, true), ("", Back, 400, false),
    ("to Search, with its keyboard", Go(Page::Search), 500, true), ("typing", Word, 900, true), ("", Still, 1500, false), ("the keyboard goes", Back, 400, true), ("results", Swipe((0.5, 0.7), (0.5, 0.3)), 900, true), ("it comes", Keyboard, 400, true),
    ("to Weather", Go(Page::Weather), 400, true), ("to Settings", Go(Page::Settings), 400, true), ("settings down", Swipe((0.4, 0.75), (0.4, 0.2)), 900, true),
    ("quick settings", Quick(true), 400, true), ("and away", Quick(false), 400, true),
    ("home again", Go(Page::Home), 500, true),
];

/// Starts a step. A swipe goes on in `drag`.
pub fn begin(w: &MainWindow, d: Do) {
    let a = App::get(w);
    match d {
        Go(p) => a.invoke_go(p), Back => a.invoke_back(), Player => a.set_player_open(true), Lyrics => a.invoke_open_lyrics(), Queue => a.invoke_open_sheet(Sheet::Queue),
        Quick(on) => a.invoke_quick_open(on), Keyboard => a.invoke_type_here(), Still | Swipe(..) => {}
        Word => { for (x, y) in [(8.5, 0.5), (8.5, 0.5), (1.0, 1.5)] { a.invoke_key_touch(0, x, y); a.invoke_key_touch(2, x, y); } }
        Open(kind) => {
            let start = format!("spotify:{kind}:");
            let u = a.get_shelves().iter().flat_map(|s| s.cards.iter().collect::<Vec<_>>()).map(|c| c.uri).find(|u| u.starts_with(&start));
            if let Some(u) = u { a.invoke_open_card(u); }
        }
    }
}
/// A finger that takes a fifth of a second and lets go while moving.
pub struct Drag { finger: Finger, from: (f32, f32), to: (f32, f32), up: bool }
const LONG: f32 = 200.0;
impl Drag {
    pub fn new(w: &MainWindow, d: Do) -> Option<Self> {
        let Swipe(a, b) = d else { return None };
        let (x, y) = models::window();
        let (from, to) = ((a.0 * x, a.1 * y), (b.0 * x, b.1 * y));
        let position = LogicalPosition::new(from.0, from.1);
        let _ = w.window().dispatch_event_with_result(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        Some(Self { finger: Finger::down(position), from, to, up: false })
    }
    /// `ms` since it began
    pub fn at(&mut self, w: &MainWindow, ms: f32) {
        if self.up { return; }
        let k = (ms / LONG).min(1.0);
        let position = self.finger.moved(LogicalPosition::new(self.from.0 + (self.to.0 - self.from.0) * k, self.from.1 + (self.to.1 - self.from.1) * k));
        self.up = k == 1.0;
        let _ = w.window().dispatch_event_with_result(if self.up { WindowEvent::PointerReleased { position, button: PointerEventButton::Left } } else { WindowEvent::PointerMoved { position } });
        if self.up { let _ = w.window().dispatch_event_with_result(WindowEvent::PointerExited); }
    }
}

struct Tour { step: usize, since: Instant, drag: Option<Drag>, late: u32, counted: u32 }
thread_local! { static ON: RefCell<Option<(Tour, Timer)>> = const { RefCell::new(None) }; }
pub fn start(w: slint::Weak<MainWindow>) {
    if ON.with(|o| o.borrow().is_some()) { return; }
    eprintln!("tour: size {}, {} MB", models::scale(), perf::memory_mb());
    let t = Timer::default();
    // about as often as the touch panel tells of a finger
    t.start(TimerMode::Repeated, Duration::from_millis(8), move || if let Some(w) = w.upgrade() { tick(&w) });
    ON.with(|o| *o.borrow_mut() = Some((Tour { step: usize::MAX, since: Instant::now(), drag: None, late: 0, counted: 0 }, t)));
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
        let Some(s) = STEPS.get(t.step) else {
            let m = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
            let mb = |k: &str| m.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024;
            eprintln!("tour: done, {} late in {} steps that moved. Memory {} MB now, {} MB of it our own, {} MB at most", t.late, t.counted, mb("VmRSS:"), mb("RssAnon:"), mb("VmHWM:"));
            return;
        };
        app::ui(|s| s.touched());
        begin(w, s.1);
        t.drag = Drag::new(w, s.1);
    } else if let Some(d) = &mut t.drag { d.at(w, ms as f32); }
    ON.with(|o| *o.borrow_mut() = Some((t, timer)));
}
