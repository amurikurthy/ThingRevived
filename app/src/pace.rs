//! When to draw. In 120 mode each refresh of the panel gets a second drawing, if there is time for it.
use std::sync::atomic::{AtomicBool, Ordering};

/// Two drawings for each refresh. Set from Settings and the frame rate test.
pub static DOUBLE: AtomicBool = AtomicBool::new(true);
/// Set while 120 is asked for and the chip cannot keep up with it.
pub static HELD: AtomicBool = AtomicBool::new(false);

/// The display needs the new picture this long before the refresh.
const LEAD: u64 = 2_500_000;

/// Times are nanoseconds. `refresh` is when the panel last changed pictures.
pub struct Pace { pub period: u64, pub refresh: u64, pub drawn: u32, pub cpu: Recent, pub gpu: Recent, late: u32, good: u32, single_until: u64, pause: u64 }
#[derive(Default)]
pub struct Recent { v: [u64; 24], n: usize }
impl Recent {
    pub fn add(&mut self, x: u64) { self.v[self.n % 24] = x; self.n += 1; }
    pub fn most(&self) -> u64 { self.v.iter().copied().max().unwrap_or(0) }
}
impl Pace {
    pub fn new(period: u64) -> Self { Self { period, refresh: 0, drawn: 0, cpu: Recent::default(), gpu: Recent::default(), late: 0, good: 0, single_until: 0, pause: 4_000_000_000 } }
    /// In step with the panel, so that the next refresh can be aimed at.
    pub fn running(&self, t: u64) -> bool { t < self.refresh + self.period }
    pub fn double(&self, t: u64) -> bool { DOUBLE.load(Ordering::Relaxed) && self.running(t) && t >= self.single_until }
    pub fn deadline(&self) -> u64 { self.refresh + self.period - LEAD }
    /// When the second drawing should start, if there is time for it: halfway, or sooner if it takes long.
    pub fn second(&self, t: u64) -> Option<u64> {
        let latest = self.deadline().saturating_sub(self.cpu.most() + self.gpu.most());
        let at = t.max(latest.min(self.refresh + self.period / 2));
        (self.drawn == 1 && self.double(t) && at <= latest).then_some(at)
    }
    pub fn refreshed(&mut self, at: u64) {
        let gap = at.saturating_sub(self.refresh);
        // The panel missed a turn while things were moving. If that keeps happening, drawing twice is
        // what costs it, so stop for a while, and longer each time.
        if self.drawn > 0 && gap > self.period * 3 / 2 && gap < self.period * 6 && self.double(self.refresh) { self.late += 1; }
        else { self.good += 1; if self.good % 60 == 0 { self.late = self.late.saturating_sub(1); } }
        if self.late >= 3 { self.late = 0; self.single_until = at + self.pause; self.pause = (self.pause * 2).min(120_000_000_000); }
        HELD.store(DOUBLE.load(Ordering::Relaxed) && at < self.single_until, Ordering::Relaxed);
        self.refresh = at;
        self.drawn = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u64 = 16_666_667;
    #[test]
    fn a_second_drawing_only_with_time_for_it() {
        let mut p = Pace::new(T);
        p.refreshed(1_000 * T);
        let t = p.refresh;
        assert_eq!(p.second(t), None); // nothing drawn yet
        p.drawn = 1;
        p.cpu.add(2_000_000); p.gpu.add(2_000_000);
        assert_eq!(p.second(t + 3_000_000), Some(t + T / 2));
        assert_eq!(p.second(t + 12_000_000), None);
        p.gpu.add(5_000_000);
        assert_eq!(p.second(t + 3_000_000), Some(t + T - LEAD - 7_000_000)); // dearer, so it starts earlier
        assert_eq!(p.second(t + 8_000_000), None);
    }
    #[test]
    fn missed_refreshes_stop_the_second_drawing_for_a_while() {
        let mut p = Pace::new(T);
        let mut t = 1_000 * T;
        p.refreshed(t);
        for _ in 0..3 { p.drawn = 2; t += 2 * T; p.refreshed(t); }
        p.drawn = 1;
        assert_eq!(p.second(t), None);
        p.refresh += 5_000_000_000;
        assert!(p.second(p.refresh).is_some());
    }
}
