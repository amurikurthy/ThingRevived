//! What the drawing loop measured, for the log and src/tour.rs.
use std::cell::RefCell;

#[derive(Default)]
struct Perf { gpu: String, input: Option<u64>, last: u64, drawn: u32, before: u32, gaps: Vec<u64>, late: u32, cpu: Vec<u64>, gpu_ns: Vec<u64>, uploads: Vec<u64>, answers: Vec<u64> }
thread_local! { static P: RefCell<Perf> = RefCell::default(); }
fn with<T>(f: impl FnOnce(&mut Perf) -> T) -> T { P.with(|p| f(&mut p.borrow_mut())) }

/// Monotonic nanoseconds, the clock that the display and the touch panel stamp their events with.
pub fn now() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

/// Called when a knob, key or touch event reaches the UI thread.
pub fn input() { with(|p| { p.input.get_or_insert_with(now); }) }
/// The first press that the next drawing answers.
pub fn take_input() -> Option<u64> { with(|p| p.input.take()) }
pub fn gpu_name(n: &str) { eprintln!("renderer: {n}"); with(|p| p.gpu = n.into()) }
/// One drawing: processor time in all, and the part of it spent copying pictures to the graphics chip.
pub fn drawn(cpu: u64, uploads: u64) { with(|p| { p.before += 1; p.cpu.push(cpu); p.uploads.push(uploads); }) }
pub fn gpu(ns: u64) { with(|p| p.gpu_ns.push(ns)) }
/// A picture reached the panel at `at`; `press` is the first press it answers.
/// `missed` counts the refreshes before it that should have had one.
pub fn shown(at: u64, period: u64, press: Option<u64>, missed: u32) {
    with(|p| {
        if let Some(i) = press { p.answers.push(at.saturating_sub(i)); }
        let g = at.saturating_sub(p.last);
        p.last = at;
        p.late += missed;
        let drawn = std::mem::take(&mut p.before);
        // any other long gap means that nothing was moving
        if missed > 0 || g < period * 3 / 2 { p.gaps.push(g); p.drawn += drawn; }
    })
}

/// Times are milliseconds: the middle one for the knob, and for the rest the one that only 1 in 20 beat.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Report { pub gpu: String, pub software: bool, pub drawn: f32, pub shown: f32, pub late: u32, pub worst: f32, pub cpu: f32, pub usual: f32, pub gpu_usual: f32, pub gpu_ms: f32, pub uploads: f32, pub answer: f32, pub answer_most: f32, pub answers: usize, pub moving: bool }
impl Report {
    pub fn rate(&self) -> String { format!("{:.0} drawn, {:.0} shown a second, {} late, worst {:.0} ms", self.drawn, self.shown, self.late, self.worst) }
    pub fn cost(&self) -> String {
        // what is usual, and what only 1 drawing in 20 went over
        let answer = if self.answer > 0.0 { format!(", a press shows after {:.0} to {:.0} ms ({})", self.answer, self.answer_most, self.answers) } else { String::new() };
        format!("CPU {:.1} to {:.1} ms, {:.1} of it covers   GPU {:.1} to {:.1} ms{answer}", self.usual, self.cpu, self.uploads, self.gpu_usual, self.gpu_ms)
    }
}

fn at(v: &mut [u64], part: f32) -> f32 { if v.is_empty() { return 0.0; } v.sort_unstable(); v[((v.len() - 1) as f32 * part) as usize] as f32 / 1e6 }
fn summarize(p: &mut Perf) -> Report {
    let s = p.gaps.iter().sum::<u64>() as f32 / 1e9;
    let g = p.gpu.to_lowercase();
    let per = |n: usize| if s > 0.0 { n as f32 / s } else { 0.0 };
    Report {
        gpu: p.gpu.clone(), software: p.gpu.is_empty() || g.contains("llvmpipe") || g.contains("softpipe") || g.contains("swrast"),
        drawn: per(p.drawn as usize), shown: per(p.gaps.len()), late: p.late, worst: at(&mut p.gaps, 1.0),
        usual: at(&mut p.cpu, 0.5), gpu_usual: at(&mut p.gpu_ns, 0.5), cpu: at(&mut p.cpu, 0.95), gpu_ms: at(&mut p.gpu_ns, 0.95), uploads: at(&mut p.uploads, 0.95), answer: at(&mut p.answers, 0.5), answer_most: at(&mut p.answers, 1.0), answers: p.answers.len(), moving: !p.gaps.is_empty(),
    }
}
/// Numbers since the last call.
pub fn take() -> Report {
    with(|p| {
        let r = summarize(p);
        // a press that changed nothing on the screen isn't answered by what comes much later
        *p = Perf { gpu: std::mem::take(&mut p.gpu), last: p.last, ..Default::default() };
        r
    })
}

pub fn memory_mb() -> u32 {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split(' ').nth(1)?.parse::<u32>().ok()).map_or(0, |p| p * 4 / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        const T: u64 = 16_666_667;
        gpu_name("Mali-G31 (Panfrost)");
        shown(1_000 * T, T, None, 0);
        take();
        for i in [1, 2, 4] { drawn(3_000_000, 0); drawn(5_000_000, 1_000_000); shown((1_000 + i) * T, T, (i == 2).then_some(1_001 * T), (i == 4) as u32); }
        let r = take();
        assert!((r.shown - 45.0).abs() < 0.1 && (r.drawn - 90.0).abs() < 0.1, "{r:?}");
        assert_eq!((r.late, r.software, r.uploads, r.answer.round()), (1, false, 1.0, 17.0));
        assert!(!take().moving);
    }
}
