//! A finger on the screen, before the screen's own parts see it.
//!
//! Home has shelves that go sideways on a page that goes up and down, and there a finger is held back until
//! it is clear what it wants. Passed on at once, the page would keep the touch from the shelf for a tenth of
//! a second and the shelf would then jump after it, a thumb that sets out in an arc would move the page, and
//! a short flick could open the album it began on. So:
//!
//! - The direction is decided once the finger has gone as far as Android asks for, from the way it went and
//!   the way it is going. When it is close, the shelf under it wins, and a swipe that set out upward but then
//!   turned sideways is given to the shelf after all.
//! - Only the one that the swipe is meant for hears of it, starting where the decision fell, so nothing jumps.
//! - Only a finger that lifts without having gone anywhere is a press. One that stops a moving list is not.
use i_slint_core::input::TouchPhase as Phase;
use slint::{LogicalPosition as At, Window};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// From here down a finger may go anywhere, which is what the keyboard needs while it is up.
pub static FREE: AtomicU32 = AtomicU32::new(u32::MAX);
/// How far a finger goes before it is a swipe and not a press: Android's 8.
const FAR: f32 = 8.0;
/// The lists here want this much themselves before they move.
const LIST: f32 = 8.0;
/// A finger that rests this long shows what it is on.
pub const REST: u64 = 110_000_000;
const MS: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way { Unsure, Across, Along, Free }
/// What the screen is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Say {
    /// Shelves hear of the finger directly, and the page doesn't.
    Across(bool),
    Touch(Phase, At, u64),
}
/// `shelves`: it came down among them. `gliding`: something was still moving, and this stops it.
/// `across`: what moved was a shelf.
#[derive(Clone, Copy, Debug, Default)]
pub struct Under { pub shelves: bool, pub gliding: bool, pub across: bool }

#[derive(Debug)]
pub struct Finger { from: At, began: u64, last: At, way: Way, under: Under, told: bool, off: (f32, f32), turned: At, trail: Vec<(u64, At)>, out: Vec<Say> }
impl Finger {
    pub fn down(at: At, t: u64, under: Under) -> Self {
        let free = at.y >= FREE.load(Ordering::Relaxed) as f32;
        let mut f = Self { from: at, began: t, last: at, way: if free { Way::Free } else { Way::Unsure }, under, told: false, off: (0.0, 0.0), turned: at, trail: vec![(t, at)], out: vec![] };
        if !under.shelves || free { f.tell(at, t); }
        // what moves has to stop at once
        else if under.gliding { f.out.push(Say::Across(under.across)); f.tell(at, t); }
        f
    }
    fn tell(&mut self, at: At, t: u64) { self.told = true; self.out.push(Say::Touch(Phase::Started, at, t)); }
    /// What there is to say since the last time.
    pub fn take(&mut self) -> Vec<Say> { std::mem::take(&mut self.out) }
    /// When to call `rest`, if it has not moved by then.
    pub fn due(&self) -> Option<u64> { (!self.told).then_some(self.began + REST) }
    pub fn rest(&mut self, t: u64) {
        if self.due().is_some_and(|d| t >= d) { self.out.push(Say::Across(false)); let at = self.from; self.tell(at, t); }
    }

    pub fn moved(&mut self, at: At, t: u64) {
        self.last = at;
        if self.under.shelves && self.way != Way::Free { return self.moved_on_shelves(at, t); }
        let (dx, dy) = ((at.x - self.from.x).abs(), (at.y - self.from.y).abs());
        if self.way == Way::Unsure && dx.max(dy) > 6.0 { self.way = if dx > dy { Way::Across } else { Way::Along }; }
        let at = match self.way { Way::Unsure => self.from, Way::Across => At::new(at.x, self.from.y), Way::Along => At::new(self.from.x, at.y), Way::Free => at };
        self.out.push(Say::Touch(Phase::Moved, at, t));
    }
    fn moved_on_shelves(&mut self, at: At, t: u64) {
        self.trail.push((t, at));
        self.trail.retain(|(then, _)| t.saturating_sub(*then) <= 50 * MS || *then == self.began);
        if self.way == Way::Unsure {
            let Some(way) = self.decide(at) else { return };
            self.set_out(way, at, t);
        } else if self.way == Way::Along && self.turns(at) {
            // The page has moved a little by now. It is stopped where it is, by a touch that does nothing.
            let p = self.place(at);
            for s in [Phase::Cancelled, Phase::Started, Phase::Cancelled] { self.out.push(Say::Touch(s, p, t)); }
            self.told = false;
            self.set_out(Way::Across, at, t);
        }
        let p = self.place(at);
        self.out.push(Say::Touch(Phase::Moved, p, t));
    }
    fn decide(&self, at: At) -> Option<Way> {
        let (dx, dy) = ((at.x - self.from.x).abs(), (at.y - self.from.y).abs());
        let gone = dx.hypot(dy);
        if gone < FAR { return None; }
        // the last twentieth of a second counts as well, since that is where it is going
        let then = self.trail.iter().find(|(t, _)| *t != self.began).map_or(self.from, |x| x.1);
        let (x, y) = (dx + (at.x - then.x).abs(), dy + (at.y - then.y).abs());
        if x >= y * 0.8 { return Some(Way::Across); }
        // not clear yet: a little further says more
        if x >= y * 0.45 && gone < 2.0 * FAR { return None; }
        Some(if x >= y * 0.7 { Way::Across } else { Way::Along })
    }
    /// It set out up or down, but not far, and has gone sideways since.
    fn turns(&self, at: At) -> bool {
        let then = self.trail.iter().find(|(t, _)| *t != self.began).map_or(self.from, |x| x.1);
        let (dx, dy) = ((at.x - then.x).abs(), (at.y - then.y).abs());
        (self.from.y - at.y).abs() < 8.0 * FAR && (at.x - self.turned.x).abs() > 1.5 * FAR && dx > FAR && dx > 1.8 * dy
    }
    fn set_out(&mut self, way: Way, at: At, t: u64) {
        let across = way == Way::Across;
        let fresh = !(self.told && across == (self.under.gliding && self.under.across) && t.saturating_sub(self.began) < 400 * MS);
        if self.told && fresh { let from = self.from; self.out.push(Say::Touch(Phase::Cancelled, from, t)); }
        (self.way, self.turned) = (way, at);
        // The list moves by as much as the finger does from here on: it is told of a start that lies as far
        // back as it wants to see before it moves.
        let back = |d: f32| if d < 0.0 { -LIST - 0.01 } else { LIST + 0.01 };
        self.off = if across { (self.from.x + back(at.x - self.from.x) - at.x, 0.0) } else { (0.0, self.from.y + back(at.y - self.from.y) - at.y) };
        if fresh {
            self.out.push(Say::Across(across));
            let (from, began) = (self.from, self.began);
            self.tell(from, began);
        }
    }
    fn place(&self, at: At) -> At {
        match self.way { Way::Across => At::new(at.x + self.off.0, self.from.y), Way::Along => At::new(self.from.x, at.y + self.off.1), _ => at }
    }

    pub fn up(&mut self, t: u64) {
        if self.under.shelves && self.way == Way::Unsure {
            if !self.told { let from = self.from; self.out.push(Say::Across(false)); self.tell(from, t); }
            // a touch that stopped something opens nothing
            let p = self.from;
            return self.out.push(Say::Touch(if self.under.gliding { Phase::Cancelled } else { Phase::Ended }, p, t));
        }
        let at = match self.way { Way::Unsure => self.from, Way::Free => self.last, w if self.under.shelves => { let _ = w; self.place(self.last) } Way::Across => At::new(self.last.x, self.from.y), Way::Along => At::new(self.from.x, self.last.y) };
        let still = self.way == Way::Unsure && self.under.gliding;
        self.out.push(Say::Touch(if still { Phase::Cancelled } else { Phase::Ended }, at, t));
    }
    pub fn cancel(&mut self, t: u64) { if self.told { let p = self.place(self.last); self.out.push(Say::Touch(Phase::Cancelled, p, t)); } self.told = true; }
    pub fn scrolled(&self) -> Option<bool> { match self.way { Way::Across => Some(true), Way::Along => Some(false), _ => None } }
}

/// All fingers on the glass. The Car Thing's own loop, the tests and the tour all go through this.
#[derive(Default)]
pub struct Glass { fingers: std::collections::BTreeMap<u32, Finger> }
/// What the screen's clock counts from.
pub static START: AtomicU64 = AtomicU64::new(0);
/// The time of a finger that isn't there, for the tests and the tour.
pub fn tick() -> u64 { START.load(Ordering::Relaxed) + i_slint_core::animations::current_tick().as_nanos() }
thread_local! {
    /// Whether shelves are at a place, and how to tell them (app.rs knows).
    static HOME: RefCell<Option<(Box<dyn Fn(At) -> bool>, Box<dyn Fn(bool)>)>> = const { RefCell::new(None) };
    static VOID: Cell<bool> = const { Cell::new(false) };
    /// The last swipe, and whether it was a shelf's.
    static SWIPED: Cell<(u64, bool)> = const { Cell::new((0, false)) };
    /// Where it began.
    static FROM: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}
pub fn home(over: impl Fn(At) -> bool + 'static, across: impl Fn(bool) + 'static) { HOME.with(|h| *h.borrow_mut() = Some((Box::new(over), Box::new(across)))); }
/// The knob takes over from a list that still glides: it stops where it is, by a touch that does nothing.
pub fn halt(w: &Window) {
    let ((then, _), t) = (SWIPED.get(), tick());
    if then == 0 || t.saturating_sub(then) > 3_000 * MS || !w.has_active_animations() { return; }
    let (mut g, at) = (Glass::default(), At::new(FROM.get().0, FROM.get().1));
    g.event(w, 9, Phase::Started, at, t);
    g.event(w, 9, Phase::Cancelled, at, t);
    SWIPED.set((0, false));
}
/// Whether what looks like a press right now is the end of a touch that was taken back.
pub fn void() -> bool { VOID.get() }
impl Glass {
    pub fn event(&mut self, w: &Window, id: u32, phase: Phase, at: At, t: u64) {
        match phase {
            Phase::Started => {
                let (then, across) = SWIPED.get();
                let shelves = HOME.with(|h| h.borrow().as_ref().is_some_and(|h| h.0(at)));
                // right after a swipe a touch is never a press, even when that swipe had nothing left to move
                let since = t.saturating_sub(then);
                let gliding = then != 0 && (since < 250 * MS || (since < 3_000 * MS && w.has_active_animations()));
                self.fingers.insert(id, Finger::down(at, t, Under { shelves, gliding, across }));
            }
            Phase::Moved => if let Some(f) = self.fingers.get_mut(&id) { f.moved(at, t); },
            Phase::Ended => if let Some(f) = self.fingers.get_mut(&id) { f.up(t); if let Some(a) = f.scrolled() { SWIPED.set((t, a)); FROM.set((f.from.x, f.from.y)); } else { SWIPED.set((0, false)); } },
            Phase::Cancelled => if let Some(f) = self.fingers.get_mut(&id) { f.cancel(t); },
        }
        self.pass_on(w, id);
        if matches!(phase, Phase::Ended | Phase::Cancelled) { self.fingers.remove(&id); }
    }
    pub fn due(&self) -> Option<u64> { self.fingers.values().filter_map(Finger::due).min() }
    pub fn rest(&mut self, w: &Window, t: u64) {
        let ids: Vec<u32> = self.fingers.keys().copied().collect();
        for id in ids { if let Some(f) = self.fingers.get_mut(&id) { f.rest(t); } self.pass_on(w, id); }
    }
    fn pass_on(&mut self, w: &Window, id: u32) {
        let Some(f) = self.fingers.get_mut(&id) else { return };
        for s in f.take() {
            match s {
                Say::Across(on) => HOME.with(|h| if let Some(h) = &*h.borrow() { h.1(on) }),
                Say::Touch(phase, at, t) => {
                    // Slint ends a cancelled touch like any other, so what it was on takes it for a press. While
                    // that happens, presses are not listened to.
                    VOID.set(phase == Phase::Cancelled);
                    let event_time = Some(i_slint_core::animations::Instant::from_nanos(t.saturating_sub(START.load(Ordering::Relaxed))));
                    let position = i_slint_core::lengths::logical_point_from_api(at);
                    let _ = w.dispatch_event_with_result(slint::platform::WindowEvent::internal(i_slint_core::platform::InternalEvent::Touch { id: id as i32, position, phase, event_time, history: Default::default() }));
                    VOID.set(false);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHELF: Under = Under { shelves: true, gliding: false, across: false };
    /// Goes through `to`, 8 ms apart, and tells the way it took, how far the list was moved, and whether it was a press.
    fn go(under: Under, to: &[(f32, f32)]) -> (&'static str, f32, bool) {
        let mut f = Finger::down(At::new(400.0, 200.0), 0, under);
        for (i, (x, y)) in to.iter().enumerate() { f.moved(At::new(400.0 + x, 200.0 + y), (i as u64 + 1) * 8 * MS); }
        f.up((to.len() as u64 + 1) * 8 * MS);
        let way = match f.scrolled() { Some(true) => "across", Some(false) => "along", None => "none" };
        let (mut start, mut far, mut press) = (At::default(), 0.0f32, false);
        for s in f.take() {
            match s {
                Say::Touch(Phase::Started, p, _) => { start = p; far = 0.0; }
                Say::Touch(Phase::Moved, p, _) => { let d = if way == "across" { p.x - start.x } else { p.y - start.y }; far = (d.abs() - LIST).max(0.0) * d.signum(); press = false; }
                Say::Touch(Phase::Ended, p, _) => press = (p.x - start.x).abs() + (p.y - start.y).abs() < LIST,
                _ => press = false,
            }
        }
        (way, far, press)
    }
    fn line(x: f32, y: f32, n: usize) -> Vec<(f32, f32)> { (1..=n).map(|i| (x * i as f32 / n as f32, y * i as f32 / n as f32)).collect() }

    #[test]
    fn a_thumb_goes_in_an_arc() {
        // straight, slanting, and in an arc that first goes up, down, or up and back
        assert_eq!(go(SHELF, &line(-200.0, 0.0, 20)).0, "across");
        assert_eq!(go(SHELF, &line(-200.0, 150.0, 20)).0, "across");
        assert_eq!(go(SHELF, &line(150.0, -170.0, 20)).0, "across");
        for up in [-1.0, 1.0] {
            let arc: Vec<_> = (1..=30).map(|i| { let a = i as f32 / 30.0 * 1.5; (-200.0 * (1.0 - a.cos()), up * 60.0 * a.sin()) }).collect();
            assert_eq!(go(SHELF, &arc).0, "across", "{up}");
            let hook: Vec<_> = (1..=4).map(|i| (-0.5 * i as f32, up * 4.0 * i as f32)).chain((1..=20).map(|i| (-2.0 - 9.0 * i as f32, up * 16.0))).collect();
            assert_eq!(go(SHELF, &hook).0, "across", "{up}");
        }
        // up and down stays what it was
        assert_eq!(go(SHELF, &line(20.0, -200.0, 20)).0, "along");
        assert_eq!(go(SHELF, &line(70.0, -200.0, 20)).0, "along");
        assert_eq!(go(SHELF, &line(-40.0, 120.0, 6)).0, "along");
    }
    #[test]
    fn the_shelf_goes_with_the_finger() {
        // from where the direction was clear, without a jump
        let far = go(SHELF, &line(-200.0, 0.0, 40)).1;
        assert!((-192.0..=-189.0).contains(&far), "{far}");
        // however slowly it begins
        let far = go(SHELF, &line(-60.0, 4.0, 150)).1;
        assert!((-52.1..=-51.0).contains(&far), "{far}");
    }
    #[test]
    fn only_a_press_is_a_press() {
        assert_eq!(go(SHELF, &[]), ("none", 0.0, true));
        assert_eq!(go(SHELF, &[(2.0, 1.0), (3.0, -2.0)]).2, true);
        // short, quick flicks
        for f in [&[(-14.0, 2.0)][..], &[(-5.0, 1.0), (-22.0, 3.0)], &[(6.0, -7.0), (25.0, -12.0)], &[(3.0, -12.0)]] { let g = go(SHELF, f); assert!(!g.2 && g.0 != "none", "{f:?}"); }
        // a touch that stops something, for a moment or for longer, and one that then swipes on
        for across in [true, false] {
            let stop = Under { shelves: true, gliding: true, across };
            assert_eq!(go(stop, &[]).2, false);
            assert_eq!(go(stop, &[(1.0, 0.0); 40]).2, false);
            assert_eq!(go(stop, &line(-100.0, 5.0, 10)).0, "across");
            assert_eq!(go(stop, &line(5.0, 100.0, 10)).0, "along");
            assert!(!go(Under { shelves: false, gliding: true, across }, &[]).2);
        }
    }
    #[test]
    fn it_is_held_back_until_it_is_clear() {
        let mut f = Finger::down(At::new(400.0, 200.0), 1000, SHELF);
        assert!(f.take().is_empty());
        f.rest(1000 + REST / 2);
        assert!(f.take().is_empty());
        f.rest(1000 + REST);
        assert_eq!(f.take(), [Say::Across(false), Say::Touch(Phase::Started, At::new(400.0, 200.0), 1000 + REST)]);
        // and then it goes sideways after all: the card is let go of first
        f.moved(At::new(380.0, 200.0), 1000 + 2 * REST);
        let s = f.take();
        assert!(matches!(s[..], [Say::Touch(Phase::Cancelled, ..), Say::Across(true), Say::Touch(Phase::Started, ..), Say::Touch(Phase::Moved, ..)]), "{s:?}");
    }
    #[test]
    fn swipes_elsewhere_keep_their_direction() {
        let elsewhere = |to: &[(f32, f32)]| { let mut f = Finger::down(At::new(100.0, 100.0), 0, Under::default()); f.take(); to.iter().map(|(x, y)| { f.moved(At::new(100.0 + x, 100.0 + y), 0); match f.take()[..] { [Say::Touch(Phase::Moved, p, _)] => (p.x - 100.0, p.y - 100.0), _ => panic!() } }).collect::<Vec<_>>() };
        assert_eq!(elsewhere(&[(3.0, 2.0), (14.0, 9.0), (60.0, 40.0)]), [(0.0, 0.0), (14.0, 0.0), (60.0, 0.0)]);
        assert_eq!(elsewhere(&[(5.0, -8.0), (30.0, -50.0)]), [(0.0, -8.0), (0.0, -50.0)]);
    }
}
