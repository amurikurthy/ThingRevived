//! A finger on the screen, before the screen's own parts see it.
//!
//! A swipe is held to the direction it sets out in. Shelves that go sideways lie on a page that goes up and
//! down, and a thumb never moves quite straight: without this, whichever of the two notices first takes the
//! swipe, and a sideways one often ended up moving the page.
use slint::LogicalPosition as At;
use std::sync::atomic::{AtomicU32, Ordering};

/// From here down a finger may go anywhere, which is what the keyboard needs while it is up.
pub static FREE: AtomicU32 = AtomicU32::new(u32::MAX);
/// How far a finger goes before it is a swipe and not a press.
const FAR: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way { Unsure, Across, Along, Free }
pub struct Finger { from: At, way: Way }
impl Finger {
    pub fn down(at: At) -> Self { Self { from: at, way: if at.y >= FREE.load(Ordering::Relaxed) as f32 { Way::Free } else { Way::Unsure } } }
    /// Where the screen is told that the finger is.
    pub fn moved(&mut self, at: At) -> At {
        let (dx, dy) = ((at.x - self.from.x).abs(), (at.y - self.from.y).abs());
        if self.way == Way::Unsure && dx.max(dy) > FAR { self.way = if dx > dy { Way::Across } else { Way::Along }; }
        match self.way { Way::Unsure => self.from, Way::Across => At::new(at.x, self.from.y), Way::Along => At::new(self.from.x, at.y), Way::Free => at }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swipes_keep_their_direction() {
        let go = |to: &[(f32, f32)]| { let mut f = Finger::down(At::new(100.0, 100.0)); to.iter().map(|(x, y)| { let p = f.moved(At::new(100.0 + x, 100.0 + y)); (p.x - 100.0, p.y - 100.0) }).collect::<Vec<_>>() };
        assert_eq!(go(&[(3.0, 2.0), (14.0, 9.0), (60.0, 40.0)]), [(0.0, 0.0), (14.0, 0.0), (60.0, 0.0)]);
        assert_eq!(go(&[(5.0, -8.0), (30.0, -50.0)]), [(0.0, -8.0), (0.0, -50.0)]);
    }
}
