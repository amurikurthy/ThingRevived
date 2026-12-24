//! Frame timing from the renderer itself, for the on-screen readout and the frame test.
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Perf { began: Option<Instant>, last: Option<Instant>, gaps: Vec<u32>, draws: Vec<u32>, input: Option<Instant>, answers: Vec<u32>, gpu: String }
thread_local! { static P: RefCell<Perf> = RefCell::default(); }

#[derive(Default, Debug, PartialEq)]
pub struct Report { pub gpu: String, pub software: bool, pub frames: usize, pub fps: f32, pub worst_ms: f32, pub late: usize, pub draw_ms: f32, pub answer_ms: f32 }

/// Called when a knob or key event reaches the UI thread.
pub fn input() { P.with(|p| { p.borrow_mut().input.get_or_insert(Instant::now()); }); }

pub fn attach(w: &slint::Window) {
    let _ = w.set_rendering_notifier(|state, api| {
        let now = Instant::now();
        P.with(|p| {
            let mut p = p.borrow_mut();
            match state {
                slint::RenderingState::RenderingSetup => {
                    if let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = api {
                        type GetString = unsafe extern "C" fn(u32) -> *const std::ffi::c_char;
                        let f = get_proc_address(c"glGetString");
                        if !f.is_null() {
                            let s = unsafe { std::mem::transmute::<*const std::ffi::c_void, GetString>(f)(0x1F01) };
                            if !s.is_null() { p.gpu = unsafe { std::ffi::CStr::from_ptr(s) }.to_string_lossy().into(); }
                        }
                        eprintln!("renderer: {}", p.gpu);
                    }
                }
                slint::RenderingState::BeforeRendering => p.began = Some(now),
                slint::RenderingState::AfterRendering => {
                    if let Some(b) = p.began.take() { p.draws.push((now - b).as_micros() as u32); }
                    if let Some(i) = p.input.take() { p.answers.push((now - i).as_micros() as u32); }
                    if let Some(l) = p.last { let g = now - l; if g < Duration::from_millis(120) { p.gaps.push(g.as_micros() as u32); } }
                    p.last = Some(now);
                }
                _ => {}
            }
        });
    });
}

fn median(v: &mut [u32]) -> f32 { if v.is_empty() { return 0.0; } v.sort_unstable(); v[v.len() / 2] as f32 / 1000.0 }

pub fn summarize(gpu: &str, gaps: &mut [u32], draws: &mut [u32], answers: &mut [u32]) -> Report {
    let total: u64 = gaps.iter().map(|g| *g as u64).sum();
    let g = gpu.to_lowercase();
    Report {
        gpu: gpu.into(), software: gpu.is_empty() || g.contains("llvmpipe") || g.contains("softpipe") || g.contains("swrast"),
        frames: gaps.len(), fps: if total == 0 { 0.0 } else { gaps.len() as f32 * 1e6 / total as f32 },
        worst_ms: gaps.iter().max().copied().unwrap_or(0) as f32 / 1000.0,
        // a 60 Hz panel shows a frame every 16.7 ms; past 25 one was missed
        late: gaps.iter().filter(|g| **g > 25_000).count(), draw_ms: median(draws), answer_ms: median(answers),
    }
}

/// Numbers since the last call.
pub fn take() -> Report {
    P.with(|p| {
        let mut p = p.borrow_mut();
        let p = &mut *p;
        let r = summarize(&p.gpu, &mut p.gaps, &mut p.draws, &mut p.answers);
        p.gaps.clear(); p.draws.clear(); p.answers.clear();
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
        let r = summarize("Mali-G31 (Panfrost)", &mut [16_667, 16_667, 33_333], &mut [3000, 5000, 4000], &mut []);
        assert_eq!((r.frames, r.late, r.software), (3, 1, false));
        assert!((r.fps - 45.0).abs() < 0.1 && r.draw_ms == 4.0);
        assert!(summarize("llvmpipe (LLVM 19)", &mut [], &mut [], &mut []).software);
    }
}
