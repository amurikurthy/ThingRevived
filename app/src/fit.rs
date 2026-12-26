//! Test build only: walks through everything that is on screen and says what doesn't fit: words over other
//! words or pictures, words cut off or at the very edge of the shape they stand on, and anything under the knob.
use i_slint_core::items::{BasicBorderRectangle, BorderRectangle, Clip, ComplexText, Flickable, ImageItem, Opacity, Rectangle, SimpleText, TextHorizontalAlignment as H, TextOverflow, TextVerticalAlignment as V, TextWrap};
use i_slint_core::item_rendering::{PlainOrStyledText, RenderString};
use i_slint_core::item_tree::ItemRc;
use i_slint_core::layout::Orientation;
use i_slint_core::window::WindowInner;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area { x: f32, y: f32, r: f32, b: f32 }
impl Area {
    fn and(self, o: Area) -> Area { Area { x: self.x.max(o.x), y: self.y.max(o.y), r: self.r.min(o.r), b: self.b.min(o.b) } }
    fn w(self) -> f32 { (self.r - self.x).max(0.0) }
    fn h(self) -> f32 { (self.b - self.y).max(0.0) }
    fn size(self) -> f32 { self.w() * self.h() }
    fn holds(self, o: Area) -> bool { self.x <= o.x + 0.5 && self.y <= o.y + 0.5 && self.r >= o.r - 0.5 && self.b >= o.b - 0.5 }
}
struct Thing {
    /// the words, or nothing for a picture
    text: String,
    /// where it is, in pixels of the panel
    at: Area,
    /// the part of it that shows
    seen: Area,
    /// the shape it stands on
    on: Option<Area>,
    /// in a list, which may cut it off at its ends
    list: bool,
    short: bool,
    cut: bool,
    gone: bool,
}
struct Walk { things: Vec<Thing>, shapes: Vec<(Area, bool)>, k: f32, problems: Vec<String>, ring: Option<(Area, Area)> }

/// What is wrong, and which words had to be shortened. `over` is for screens with a card over them.
pub fn look(w: &slint::Window, k: f32, over: bool) -> (Vec<String>, Vec<String>) {
    let s = Walk::over(w, k, over);
    let ring = s.ring();
    let live: Vec<&Thing> = s.things.iter().filter(|t| !t.gone).collect();
    let mut bad = s.problems;
    if ring == Some(false) { bad.push("what the knob is on isn't all in view".into()); }
    for (i, a) in live.iter().enumerate() {
        let name = |t: &Thing| if t.text.is_empty() { format!("picture at {:.0},{:.0}", t.at.x, t.at.y) } else { format!("\"{}\"", t.text) };
        for b in &live[i + 1..] {
            if a.text.is_empty() && b.text.is_empty() { continue; }
            let o = a.seen.and(b.seen);
            // a picture that words stand on is a background
            if [(a, b), (b, a)].iter().any(|(p, t)| p.text.is_empty() && p.at.holds(t.at)) { continue; }
            if o.w() > 1.0 && o.h() > 1.0 { bad.push(format!("{} and {} overlap by {:.0} x {:.0}", name(a), name(b), o.w(), o.h())); }
        }
        let knob = Area { x: 800.0 - 52.0, y: 22.0, r: 800.0, b: 204.0 };
        let o = a.seen.and(knob);
        if o.w() > 1.0 && o.h() > 1.0 && !a.list { bad.push(format!("{} is under the knob", name(a))); }
        if a.text.is_empty() { continue; }
        if a.cut { bad.push(format!("{} is cut off", name(a))); }
        if !a.list && (a.at.y < a.seen.y - 1.0 || a.at.b > a.seen.b + 1.0 || a.at.x < a.seen.x - 1.0 || a.at.r > a.seen.r + 1.0) { bad.push(format!("{} doesn't fit where it is", name(a))); }
        if let Some(on) = a.on {
            let (x, y) = ((a.at.x - on.x).min(on.r - a.at.r), (a.at.y - on.y).min(on.b - a.at.b));
            if x < 4.0 || y < 4.0 { bad.push(format!("{} is {:.0} x {:.0} from the edge of its shape", name(a), x, y)); }
        }
    }
    let short = live.iter().filter(|t| t.short).map(|t| t.text.clone()).collect();
    bad.dedup();
    (bad, short)
}

/// Whether all of what the knob is on can be seen, or nothing if it is on nothing.
pub fn ring(w: &slint::Window, k: f32) -> Option<bool> { Walk::over(w, k, false).ring() }

impl Walk {
    fn over(w: &slint::Window, k: f32, over: bool) -> Self {
        let mut s = Walk { things: vec![], shapes: vec![], k, problems: vec![], ring: None };
        s.walk(&ItemRc::new_root(WindowInner::from_pub(w).component()), (0.0, 0.0), Area { x: 0.0, y: 0.0, r: 800.0, b: 480.0 }, false, 1.0, over);
        s
    }
    fn ring(&self) -> Option<bool> { self.ring.map(|(at, seen)| seen.holds(at)) }
    fn walk(&mut self, i: &ItemRc, from: (f32, f32), clip: Area, list: bool, seen: f32, over: bool) {
        let g = i.geometry();
        let (x, y) = (from.0 + g.origin.x, from.1 + g.origin.y);
        let at = Area { x: x * self.k, y: y * self.k, r: (x + g.size.width) * self.k, b: (y + g.size.height) * self.k };
        let (mut clip, mut list, mut seen) = (clip, list, seen);
        if let Some(c) = i.downcast::<Clip>() { if c.as_pin_ref().clip() { clip = clip.and(at); if clip.size() <= 0.0 { return; } } }
        if i.downcast::<Flickable>().is_some() { clip = clip.and(at); list = true; }
        if let Some(o) = i.downcast::<Opacity>() { seen *= o.as_pin_ref().opacity(); }
        if seen < 0.05 { return; }
        let ground = i.downcast::<Rectangle>().map(|r| (r.as_pin_ref().background(), true))
            .or_else(|| i.downcast::<BasicBorderRectangle>().map(|r| (r.as_pin_ref().background(), false)))
            .or_else(|| i.downcast::<BorderRectangle>().map(|r| (r.as_pin_ref().background(), false)));
        if let Some((b, plain)) = ground {
            let a = b.color().alpha();
            let shown = at.and(clip);
            if a == 255 && matches!(b, slint::Brush::SolidColor(_)) && shown.size() > 0.0 { self.cover(shown, over); }
            // only a shape with round corners is one that words stand on: a button, a card
            if a > 12 && !plain && at.h() > 24.0 { self.shapes.push((at, list)); }
        }
        if i.downcast::<BasicBorderRectangle>().is_some_and(|r| r.as_pin_ref().border_width().get() > 2.5) { self.ring = Some((at, at.and(clip))); }
        let pic = i.downcast::<ImageItem>().is_some_and(|p| p.as_pin_ref().source().size().width > 0);
        if pic && at.and(clip).size() > 0.0 { self.add(String::new(), at, clip, list, false, false); }
        let words = i.downcast::<ComplexText>().map(|t| { let t = t.as_pin_ref(); (text(RenderString::text(t)), t.horizontal_alignment(), t.vertical_alignment(), t.overflow() == TextOverflow::Elide, t.wrap() != TextWrap::NoWrap, t.color().color().alpha()) })
            .or_else(|| i.downcast::<SimpleText>().map(|t| { let t = t.as_pin_ref(); (text(RenderString::text(t)), t.horizontal_alignment(), t.vertical_alignment(), false, false, t.color().color().alpha()) }));
        if let Some((text, h, v, elide, wrap, alpha)) = words.filter(|w| !w.0.trim().is_empty() && w.5 > 12 && at.and(clip).size() > 0.0) {
            let _ = alpha;
            let ad = i.window_adapter().unwrap();
            let size = |o, cross: f32| i.borrow().as_ref().layout_info(o, cross, &ad, i).preferred * self.k;
            let wide = size(Orientation::Horizontal, -1.0);
            let high = size(Orientation::Vertical, if wrap { g.size.width } else { -1.0 });
            let (short, cut) = (elide && if wrap { high > at.h() + 1.0 } else { wide > at.w() + 1.0 }, !elide && if wrap { high > at.h() + 1.0 } else { wide > at.w() + 1.0 });
            let w = wide.min(at.w());
            let left = match h { H::Center => at.x + (at.w() - w) / 2.0, H::Right | H::End => at.r - w, _ => at.x };
            // of a line only the middle is ink
            let hh = if elide { high.min(at.h()) } else { high };
            let top = match v { V::Center => at.y + (at.h() - hh) / 2.0, V::Bottom => at.b - hh, _ => at.y };
            let line = size(Orientation::Vertical, if wrap { 100_000.0 } else { -1.0 }).min(hh);
            let ink = Area { x: left, y: top + line * 0.17, r: left + w, b: top + hh - line * 0.17 };
            self.add(text, ink, clip, list, short, cut);
        }
        let mut c = i.first_child();
        while let Some(n) = c { self.walk(&n, (x, y), clip, list, seen, over); c = n.next_sibling(); }
    }
    fn add(&mut self, text: String, at: Area, clip: Area, list: bool, short: bool, cut: bool) {
        let mid = Area { x: (at.x + at.r) / 2.0, y: (at.y + at.b) / 2.0, r: (at.x + at.r) / 2.0, b: (at.y + at.b) / 2.0 };
        let on = self.shapes.iter().rev().find(|(s, l)| *l == list && s.holds(mid)).map(|s| s.0);
        self.things.push(Thing { text, at, seen: at.and(clip), on, list, short, cut, gone: false });
    }
    /// Something solid is drawn over what came before.
    fn cover(&mut self, by: Area, over: bool) {
        self.shapes.retain(|s| s.0.and(by).size() < s.0.size() * 0.5);
        // half a pixel is lost where a line falls between two
        if let Some((at, s)) = &mut self.ring { let o = s.and(by); if o.w() > 1.0 && o.h() > 1.0 && !at.holds(by) { *s = Area { b: s.y, ..*s }; } }
        for t in self.things.iter_mut().filter(|t| !t.gone) {
            let o = t.seen.and(by);
            if o.size() <= 0.0 || t.seen.size() <= 0.0 { if t.seen.size() <= 0.0 { t.gone = true; } continue; }
            let part = o.size() / t.seen.size();
            if part > 0.97 || over { t.gone = true; continue; }
            if !t.list && !t.text.is_empty() && part > 0.04 { self.problems.push(format!("\"{}\" is partly behind something", t.text)); }
            // what is left of it
            let s = &mut t.seen;
            if o.w() >= s.w() - 0.5 { if o.y <= s.y + 0.5 { s.y = o.b; } else { s.b = o.y; } }
            else if o.h() >= s.h() - 0.5 { if o.x <= s.x + 0.5 { s.x = o.r; } else { s.r = o.x; } }
        }
    }
}
fn text(p: PlainOrStyledText) -> String {
    match p { PlainOrStyledText::Plain(s) => s.to_string(), _ => String::new() }
}
