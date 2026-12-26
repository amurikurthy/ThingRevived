//! Test build only: takes the steps of src/tour.rs through the real renderer, with nothing behind it, and
//! counts the work that each drawing asks of the processor and the graphics chip. The counts are the same on
//! any computer. The times are this computer's, and only good for comparing one version with another.
use crate::shots::{phone_link, ready, Event, Proxy};
use crate::{app, models, tour, App, MainWindow};
use i_slint_core::{api::{PhysicalSize, Window}, platform::*, renderer::Renderer, window::WindowAdapter};
use i_slint_renderer_femtovg::{opengl::{OpenGLBackend, OpenGLInterface}, FemtoVGRenderer, FemtoVGRendererExt};
use slint::{ComponentHandle, Global};
use std::{cell::Cell, ffi::*, rc::Rc, sync::mpsc::*, time::{Duration, Instant}};

/// An OpenGL that says yes to everything and counts.
struct Gl;
thread_local! { static CALLS: Cell<[u64; 3]> = const { Cell::new([0; 3]) }; }
fn hit(i: usize) { CALLS.with(|c| { let mut v = c.get(); v[i] += 1; c.set(v); }) }
unsafe extern "C" fn one() -> usize { 1 }
unsafe extern "C" fn zero() -> usize { 0 }
unsafe extern "C" fn draw() -> usize { hit(0); 0 }
unsafe extern "C" fn upload() -> usize { hit(1); 0 }
unsafe extern "C" fn made() -> usize { hit(2); 0 }
unsafe extern "C" fn fbo() -> usize { 0x8CD5 }
unsafe extern "C" fn iv2(_: u32, p: *mut i32) { *p = 4096; }
unsafe extern "C" fn iv3(_: u32, w: u32, p: *mut i32) { *p = if w == 0x8B84 || w == 0x8B86 || w == 0x8B89 { 0 } else { 1 }; }
unsafe extern "C" fn gen(n: i32, p: *mut u32) { thread_local! { static N: Cell<u32> = const { Cell::new(1) }; } for i in 0..n { let v = N.with(|c| { c.set(c.get() + 1); c.get() }); *p.add(i as usize) = v; } }
unsafe extern "C" fn text(w: u32) -> *const c_char { match w { 0x1F02 => c"OpenGL ES 2.0".as_ptr(), 0x8B8C => c"OpenGL ES GLSL ES 1.00".as_ptr(), 0x1F03 => c"".as_ptr(), _ => c"none".as_ptr() } }
type Bad = Box<dyn std::error::Error + Send + Sync>;
unsafe impl OpenGLInterface for Gl {
    fn ensure_current(&self) -> Result<(), Bad> { Ok(()) }
    fn swap_buffers(&self) -> Result<(), Bad> { Ok(()) }
    fn resize(&self, _: std::num::NonZeroU32, _: std::num::NonZeroU32) -> Result<(), Bad> { Ok(()) }
    fn get_proc_address(&self, n: &CStr) -> *const c_void {
        let s = n.to_str().unwrap();
        match s {
            "glGetString" => text as *const c_void, "glGetIntegerv" => iv2 as _, "glGetShaderiv" | "glGetProgramiv" => iv3 as _,
            "glCheckFramebufferStatus" => fbo as _, "glCreateShader" | "glCreateProgram" | "glGetUniformLocation" => one as _,
            "glDrawArrays" | "glDrawElements" => draw as _, "glTexImage2D" => made as _, "glTexSubImage2D" => upload as _,
            _ if s.starts_with("glGen") && !s.contains("Mipmap") => gen as _, _ => zero as _,
        }
    }
}
struct Ad { window: Window, r: FemtoVGRenderer<OpenGLBackend>, redraw: Cell<bool> }
impl WindowAdapter for Ad { fn window(&self) -> &Window { &self.window } fn size(&self) -> PhysicalSize { PhysicalSize::new(800, 480) } fn renderer(&self) -> &dyn Renderer { &self.r } fn request_redraw(&self) { self.redraw.set(true) } }
impl Ad { fn draw(&self) { self.redraw.set(false); i_slint_renderer_femtovg::set_layer_deadline(Some(Instant::now() + Duration::from_micros(350))); self.r.render_transformed(90.0, (0.0, -480.0), PhysicalSize::new(480, 800)).map(|_| ()).unwrap(); } }
struct P { a: Rc<Ad>, t: Rc<Cell<Duration>>, tx: Sender<Event> }
impl Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> { Ok(self.a.clone()) }
    fn duration_since_start(&self) -> Duration { self.t.get() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Proxy(std::sync::Mutex::new(self.tx.clone())))) }
}
fn cpu() -> f64 { let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 }; unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }; t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 / 1e6 }

pub fn run() {
    let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
    let a = Rc::<Ad>::new_cyclic(|w: &std::rc::Weak<Ad>| Ad { window: Window::new(w.clone()), r: FemtoVGRenderer::new(Gl).unwrap(), redraw: Cell::new(true) });
    let t = Rc::new(Cell::new(Duration::ZERO));
    i_slint_core::platform::set_platform(Box::new(P { a: a.clone(), t: t.clone(), tx })).map_err(|_| ()).unwrap();
    let w = MainWindow::new().unwrap();
    w.show().unwrap();
    app::start(&w, false);
    let turn = || { while let Ok(e) = rx.try_recv() { e(); } update_timers_and_animations(); if a.redraw.get() { a.draw(); } };
    // real time runs between the steps, so that answers arrive, and the time of the drawings inside them
    let wait = |ms: u64| { let e = Instant::now() + Duration::from_millis(ms); while Instant::now() < e { t.set(t.get() + Duration::from_millis(5)); turn(); std::thread::sleep(Duration::from_millis(4)); } };
    phone_link();
    for _ in 0..200 { wait(50); if App::get(&w).get_linked() { break; } }
    ready(&w); wait(3000);
    println!("linked {}, {} shelves, size {}", App::get(&w).get_linked(), slint::Model::row_count(&App::get(&w).get_shelves()), models::scale());
    println!("{:30} {:>8} {:>8} {:>8}   {:>6} {:>6}  {:>7}", "", "middle", "95%", "worst", "draws", "most", "made");
    let list = std::env::var("BENCH_LIST").ok();
    let frame = Duration::from_nanos(8_333_333);
    let mut worst: Vec<(f64, &str)> = vec![];
    for (name, step, ms, counts) in tour::STEPS {
        if !counts { tour::begin(&w, *step); wait(ms + 600); continue; }
        let (mut times, mut draws, mut covers, mut spent) = (vec![], vec![], 0, 0.0);
        let mut drag = None;
        for i in 0..(*ms * 120 / 1000) {
            t.set(t.get() + frame);
            CALLS.with(|c| c.set([0; 3]));
            let c = cpu();
            if i == 0 { tour::begin(&w, *step); drag = tour::Drag::new(&w, *step); } else if let Some(d) = &mut drag { d.at(&w, i as f32 * 1000.0 / 120.0); }
            while let Ok(e) = rx.try_recv() { e(); }
            update_timers_and_animations();
            let drew = a.redraw.get();
            if drew { a.draw(); }
            spent += cpu() - c;
            if drew { times.push(spent); spent = 0.0; let [d, u, m] = CALLS.with(|c| c.get()); if list.as_deref().is_some_and(|l| l.split(',').any(|l| l == *name || (l == "slow" && times[times.len() - 1] > 0.9))) { println!("    {name} {i:3} {:6.2} ms {d:4} draws {u:3} copied {m:3} made", times[times.len() - 1]); } draws.push(d); covers += m; }
            std::thread::sleep(if matches!(step, tour::Do::Still) { Duration::from_micros(8000) } else { Duration::from_micros(300) });
        }
        if times.is_empty() { println!("{name:30} nothing moved"); wait(300); continue; }
        times.sort_by(f64::total_cmp); draws.sort_unstable();
        let at = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
        println!("{name:30} {:8.2} {:8.2} {:8.2}   {:6} {:6}  {covers:7}   {} drawings", at(0.5), at(0.95), at(1.0), draws[draws.len() / 2], draws[draws.len() - 1], times.len());
        worst.push((at(0.95), name));
        wait(500);
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("the most work: {}", worst.iter().take(4).map(|w| format!("{} {:.2} ms", w.1, w.0)).collect::<Vec<_>>().join(", "));
}
