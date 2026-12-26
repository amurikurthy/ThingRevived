//! When to draw: twice for each refresh of the panel, always, so that the picture it takes is never more
//! than half a refresh old. There is no slower mode to fall back to. If one drawing takes unusually long,
//! only that refresh goes without its second one.

/// The display needs the new picture this long before the refresh.
const LEAD: u64 = 2_000_000;

/// Times are nanoseconds. `refresh` is when the panel last changed pictures.
pub struct Pace { pub period: u64, pub refresh: u64, pub drawn: u32, pub cpu: Recent, pub gpu: Recent, moving: bool }
#[derive(Default)]
pub struct Recent { v: [u64; 16], n: usize }
impl Recent {
    pub fn add(&mut self, x: u64) { self.v[self.n % 16] = x; self.n += 1; }
    /// What a drawing takes when nothing special happens. One slow one must not change the plan for the next.
    pub fn usual(&self) -> u64 {
        let n = self.n.min(16);
        if n == 0 { return 0; }
        let mut v = self.v;
        v[..n].sort_unstable();
        v[n * 2 / 3]
    }
}
impl Pace {
    pub fn new(period: u64) -> Self { Self { period, refresh: 0, drawn: 0, cpu: Recent::default(), gpu: Recent::default(), moving: false } }
    /// In step with the panel, so that the next refresh can be aimed at.
    pub fn running(&self, t: u64) -> bool { t < self.refresh + self.period }
    /// More was on its way at the last refresh.
    pub fn moving(&self) -> bool { self.moving }
    pub fn deadline(&self) -> u64 { self.refresh + self.period - LEAD }
    /// When the second drawing should start: halfway, or sooner if it takes long. None if it would come
    /// too late to be seen.
    pub fn second(&self, t: u64) -> Option<u64> {
        let latest = self.deadline().saturating_sub(self.cpu.usual() + self.gpu.usual());
        let at = t.max(latest.min(self.refresh + self.period / 2));
        (self.drawn == 1 && self.running(t) && at <= latest).then_some(at)
    }
    /// The panel changed pictures. `moving` says whether more are on the way. The answer is how many refreshes
    /// went without a new picture although something was moving; a pause between two movements is not that.
    pub fn refreshed(&mut self, at: u64, moving: bool) -> u32 {
        let gap = at.saturating_sub(self.refresh);
        let missed = if self.moving { ((gap + self.period / 2) / self.period).saturating_sub(1) as u32 } else { 0 };
        (self.refresh, self.drawn, self.moving) = (at, 0, moving);
        missed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u64 = 16_666_667;
    #[test]
    fn a_second_drawing_with_time_for_it() {
        let mut p = Pace::new(T);
        p.refreshed(1_000 * T, true);
        let t = p.refresh;
        assert_eq!(p.second(t), None); // nothing drawn yet
        p.drawn = 1;
        p.cpu.add(2_000_000); p.gpu.add(2_000_000);
        assert_eq!(p.second(t + 3_000_000), Some(t + T / 2));
        assert_eq!(p.second(t + 13_000_000), None);
        for _ in 0..3 { p.gpu.add(6_000_000); p.cpu.add(3_000_000); }
        assert_eq!(p.second(t + 3_000_000), Some(t + T - LEAD - 9_000_000)); // dearer, so it starts earlier
        assert_eq!(p.second(t + 8_000_000), None);
    }
    /// What used to turn 120 off: one slow drawing, short pauses, and single redraws.
    #[test]
    fn nothing_turns_it_off() {
        let mut p = Pace::new(T);
        let mut t = 1_000 * T;
        p.refreshed(t, true);
        for i in 0..200 {
            p.cpu.add(if i % 8 == 0 { 30_000_000 } else { 3_000_000 });
            p.gpu.add(3_000_000);
            t += if i % 5 == 0 { 3 * T } else { T };
            p.refreshed(t, i % 5 != 4);
            p.drawn = 1;
            if i > 8 { assert!(p.second(t + 4_000_000).is_some(), "{i}"); }
        }
    }
    #[test]
    fn only_what_was_moving_can_miss() {
        let mut p = Pace::new(T);
        p.refreshed(1_000 * T, false);
        assert_eq!(p.refreshed(1_004 * T, true), 0); // a clock that ticks
        assert_eq!(p.refreshed(1_005 * T + 90_000, true), 0);
        assert_eq!(p.refreshed(1_008 * T, false), 2);
    }
}
