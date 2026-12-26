//! Puts Slint straight on the panel: DRM for the screen, OpenGL ES for drawing, libinput for touch.
//!
//! Every refresh of the 60 Hz panel gets two drawings, the second with newer input. A small thread hands
//! the newest finished one to the display just before the panel needs it, so a slow second drawing can never
//! cost the first its place. Nothing is drawn while nothing changes.
//!
//! The panel is mounted sideways. The app draws upright into a picture of its own, which is then turned
//! onto the panel in one step, because the drawing library redraws every letter from its outline once
//! anything is turned: that took more than half of the processor time of a scroll.
//!
//! The display setup, rotation and touch handling follow Slint's own linuxkms backend 1.19.1.
use crate::pace::Pace;
use crate::perf::{self, now};
use crate::touch::Glass;
use drm::control::{connector, crtc, framebuffer, Device as Control, Event, Mode, ModeTypeFlags, PageFlipFlags};
use gbm::AsRaw;
use glutin::{config::ConfigTemplateBuilder, context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version}, display::{AsRawDisplay, GetGlDisplay}, prelude::*, surface::{Surface, SurfaceAttributesBuilder, WindowSurface}};
use i_slint_core::api::{LogicalPosition, PhysicalSize, Window};
use i_slint_core::platform::{EventLoopProxy, Platform, PlatformError, WindowEvent};
use i_slint_core::renderer::Renderer;
use i_slint_core::window::WindowAdapter;
use i_slint_renderer_femtovg::{opengl::{OpenGLBackend, OpenGLInterface}, FemtoVGRenderer, FemtoVGRendererExt};
use input::event::touch::{TouchEvent, TouchEventPosition, TouchEventSlot, TouchEventTrait};
use raw_window_handle::{GbmDisplayHandle, GbmWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::ffi::{c_void, CStr};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

type Error = Box<dyn std::error::Error + Send + Sync>;

fn wait(fd: i32, ns: u64) -> bool {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let t = libc::timespec { tv_sec: (ns / 1_000_000_000) as _, tv_nsec: (ns % 1_000_000_000) as _ };
    unsafe { libc::ppoll(&mut p, 1, &t, std::ptr::null()) > 0 }
}

// ---- display ---------------------------------------------------------------------------------

#[derive(Clone)]
struct Card(Arc<OwnedFd>);
impl AsFd for Card { fn as_fd(&self) -> BorrowedFd<'_> { self.0.as_fd() } }
impl drm::Device for Card {}
impl Control for Card {}

struct Output { card: Card, connector: connector::Handle, crtc: crtc::Handle, mode: Mode }
impl Output {
    fn open() -> Result<Self, Error> {
        let mut last: Error = "no display found".into();
        for e in std::fs::read_dir("/dev/dri")?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("card")) {
            match std::fs::OpenOptions::new().read(true).write(true).open(e.path()).map_err(Error::from).and_then(|f| Self::on(Card(Arc::new(f.into())))) { Ok(o) => return Ok(o), Err(e) => last = e }
        }
        Err(last)
    }
    fn on(card: Card) -> Result<Self, Error> {
        let r = card.resource_handles()?;
        let c = r.connectors().iter().filter_map(|h| card.get_connector(*h, false).ok()).find(|c| c.state() == connector::State::Connected).ok_or("no panel connected")?;
        let mode = *c.modes().iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).or(c.modes().first()).ok_or("no display mode")?;
        let encoder = c.current_encoder().and_then(|e| card.get_encoder(e).ok()).and_then(|e| e.crtc());
        let crtc = encoder.or_else(|| c.encoders().iter().filter_map(|h| card.get_encoder(*h).ok()).flat_map(|e| r.filter_crtcs(e.possible_crtcs())).next()).ok_or("no display pipe")?;
        Ok(Self { connector: c.handle(), card, crtc, mode })
    }
    fn size(&self) -> PhysicalSize { let (w, h) = self.mode.size(); PhysicalSize::new(w as u32, h as u32) }
    /// Nanoseconds from one refresh to the next.
    fn period(&self) -> u64 {
        let (h, v) = (self.mode.hsync().2 as u64, self.mode.vsync().2 as u64);
        if self.mode.clock() == 0 || h * v == 0 { return 16_666_667; }
        (h * v * 1_000_000 / self.mode.clock() as u64).clamp(4_000_000, 50_000_000)
    }
}

struct Framebuffer(framebuffer::Handle, Card);
impl Drop for Framebuffer { fn drop(&mut self) { let _ = self.1.destroy_framebuffer(self.0); } }
type Buffer = gbm::BufferObject<Framebuffer>;

/// A buffer without its layout named, for displays that only take plain ones.
struct Plain<'a>(&'a Buffer);
impl drm::buffer::PlanarBuffer for Plain<'_> {
    fn size(&self) -> (u32, u32) { drm::buffer::PlanarBuffer::size(self.0) }
    fn format(&self) -> drm::buffer::DrmFourcc { drm::buffer::PlanarBuffer::format(self.0) }
    fn modifier(&self) -> Option<drm::buffer::DrmModifier> { None }
    fn pitches(&self) -> [u32; 4] { drm::buffer::PlanarBuffer::pitches(self.0) }
    fn handles(&self) -> [Option<drm::buffer::Handle>; 4] { drm::buffer::PlanarBuffer::handles(self.0) }
    fn offsets(&self) -> [u32; 4] { drm::buffer::PlanarBuffer::offsets(self.0) }
}

// ---- handing pictures to the panel -------------------------------------------------------------

/// A finished drawing. `last` says that nothing newer is coming for this refresh.
struct Ready { id: u64, fb: framebuffer::Handle, fence: Option<OwnedFd>, last: bool }
impl Ready { fn done(&self, ns: u64) -> bool { self.fence.as_ref().is_none_or(|f| wait(f.as_raw_fd(), ns)) } }
#[derive(Default)]
struct Slot { newest: Option<Ready>, spare: Option<Ready>, posted: Option<u64>, deadline: u64, quit: bool }
impl Slot {
    fn push(&mut self, r: Ready) { if let Some(old) = self.newest.replace(r) { self.spare = Some(old); } }
    fn holds(&self, id: u64) -> bool { self.posted == Some(id) || [&self.newest, &self.spare].into_iter().flatten().any(|r| r.id == id) }
    /// Which drawing goes on the panel, once it is time: the newest that the GPU has finished.
    fn pick(&mut self) -> Option<Ready> {
        let spare = self.spare.take();
        if spare.is_some() && !self.newest.as_ref()?.done(0) && spare.as_ref()?.done(0) { return spare; }
        self.newest.take()
    }
}

fn poster(o: Card, pipe: crtc::Handle, slot: Arc<(Mutex<Slot>, Condvar)>) {
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -15); }
    let (m, c) = &*slot;
    let mut s = m.lock().unwrap();
    loop {
        if s.quit { return; }
        let Some(r) = s.newest.as_ref().filter(|_| s.posted.is_none()) else { s = c.wait(s).unwrap(); continue };
        let left = s.deadline.saturating_sub(now());
        if left > 0 {
            if !r.last { s = c.wait_timeout(s, Duration::from_nanos(left)).unwrap().0; continue; }
            if !r.done(0) {
                // wait for the GPU without holding up the drawing thread
                let f = r.fence.as_ref().and_then(|f| f.try_clone().ok());
                drop(s);
                if let Some(f) = f { wait(f.as_raw_fd(), left); }
                s = m.lock().unwrap();
            }
        }
        let Some(r) = s.pick() else { continue };
        match o.page_flip(pipe, r.fb, PageFlipFlags::EVENT, None) {
            Ok(()) => s.posted = Some(r.id),
            Err(e) => {
                // busy for a moment is normal; the picture stays next in line
                if e.raw_os_error() != Some(libc::EBUSY) { eprintln!("display: {e}"); }
                if s.newest.is_none() { s.newest = Some(r); }
                s = c.wait_timeout(s, Duration::from_millis(1)).unwrap().0;
            }
        }
    }
}

// ---- OpenGL ES -------------------------------------------------------------------------------

mod egl {
    use super::*;
    pub const NATIVE_FENCE: u32 = 0x3144;
    pub type Display = *const c_void;
    pub type Create = unsafe extern "C" fn(Display, u32, *const i32) -> *const c_void;
    pub type Destroy = unsafe extern "C" fn(Display, *const c_void) -> u32;
    pub type Dup = unsafe extern "C" fn(Display, *const c_void) -> i32;
    pub struct Fences { pub display: Display, pub create: Create, pub destroy: Destroy, pub dup: Dup }
}

struct Gl { turn: turn::Turn, context: PossiblyCurrentContext, surface: Surface<WindowSurface>, fences: Option<egl::Fences>, finish: unsafe extern "C" fn(), fence: Rc<RefCell<Option<OwnedFd>>> }
unsafe impl OpenGLInterface for Gl {
    fn ensure_current(&self) -> Result<(), Error> { if !self.context.is_current() { self.context.make_current(&self.surface)?; } Ok(()) }
    fn swap_buffers(&self) -> Result<(), Error> {
        self.turn.onto_panel();
        let s = self.fences.as_ref().map(|f| (f, unsafe { (f.create)(f.display, egl::NATIVE_FENCE, std::ptr::null()) })).filter(|(_, s)| !s.is_null());
        if s.is_none() { unsafe { (self.finish)() } }
        self.surface.swap_buffers(&self.context)?;
        *self.fence.borrow_mut() = s.and_then(|(f, s)| unsafe {
            let fd = (f.dup)(f.display, s);
            (f.destroy)(f.display, s);
            (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
        });
        Ok(())
    }
    fn resize(&self, _: std::num::NonZeroU32, _: std::num::NonZeroU32) -> Result<(), Error> { Ok(()) }
    fn get_proc_address(&self, name: &CStr) -> *const c_void {
        let f = self.context.display().get_proc_address(name);
        uploads::watch(name, f).or_else(|| turn::watch(name, f)).unwrap_or(f)
    }
}

/// The upright picture, and turning it onto the panel.
mod turn {
    use super::*;
    use std::ffi::c_char;
    type Bind = unsafe extern "C" fn(u32, u32);
    // what stands in for the panel while the app draws
    thread_local! { static UPRIGHT: Cell<u32> = const { Cell::new(0) }; static BIND: Cell<Option<Bind>> = const { Cell::new(None) }; }
    unsafe extern "C" fn bind(target: u32, frame: u32) { if let Some(f) = BIND.get() { f(target, if frame == 0 { UPRIGHT.get() } else { frame }) } }
    pub fn watch(name: &CStr, f: *const c_void) -> Option<*const c_void> {
        if name != c"glBindFramebuffer" || f.is_null() { return None; }
        BIND.set(Some(unsafe { std::mem::transmute::<*const c_void, Bind>(f) }));
        Some(bind as *const c_void)
    }

    macro_rules! gl { ($($name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)] struct Calls { $($name: unsafe extern "C" fn($($t),*) $(-> $r)?),* }
        impl Calls { fn find(get: &dyn Fn(&CStr) -> *const c_void) -> Result<Self, Error> { Ok(Self { $($name: {
            let f = get(CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes())?);
            if f.is_null() { return Err(concat!("no ", stringify!($name)).into()); }
            unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($t),*) $(-> $r)?>(f) }
        }),* }) } }
    } }
    gl! {
        glGenTextures: fn(i32, *mut u32); glBindTexture: fn(u32, u32); glTexParameteri: fn(u32, u32, i32);
        glTexImage2D: fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
        glGenFramebuffers: fn(i32, *mut u32); glBindFramebuffer: fn(u32, u32); glFramebufferTexture2D: fn(u32, u32, u32, u32, i32);
        glGenRenderbuffers: fn(i32, *mut u32); glBindRenderbuffer: fn(u32, u32); glRenderbufferStorage: fn(u32, u32, i32, i32); glFramebufferRenderbuffer: fn(u32, u32, u32, u32);
        glCheckFramebufferStatus: fn(u32) -> u32; glCreateShader: fn(u32) -> u32; glShaderSource: fn(u32, i32, *const *const c_char, *const i32); glCompileShader: fn(u32);
        glCreateProgram: fn() -> u32; glAttachShader: fn(u32, u32); glBindAttribLocation: fn(u32, u32, *const c_char); glLinkProgram: fn(u32); glGetProgramiv: fn(u32, u32, *mut i32);
        glUseProgram: fn(u32); glGenBuffers: fn(i32, *mut u32); glBindBuffer: fn(u32, u32); glBufferData: fn(u32, isize, *const c_void, u32);
        glEnableVertexAttribArray: fn(u32); glDisableVertexAttribArray: fn(u32); glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
        glActiveTexture: fn(u32); glDisable: fn(u32); glColorMask: fn(u8, u8, u8, u8); glViewport: fn(i32, i32, i32, i32); glClear: fn(u32); glDrawArrays: fn(u32, i32, i32);
    }
    const TEXTURE: u32 = 0x0DE1;
    const FRAME: u32 = 0x8D40;
    const BUFFER: u32 = 0x8892;

    pub struct Turn { gl: Calls, texture: u32, program: u32, corners: u32, panel: PhysicalSize }
    impl Turn {
        /// `quarters` clockwise turns take the upright picture to the panel.
        pub fn new(get: &dyn Fn(&CStr) -> *const c_void, panel: PhysicalSize, upright: PhysicalSize, quarters: usize) -> Result<Self, Error> {
            let gl = Calls::find(get)?;
            let one = |f: unsafe extern "C" fn(i32, *mut u32)| { let mut n = 0; unsafe { f(1, &mut n) }; n };
            let (texture, frame, stencil, corners) = (one(gl.glGenTextures), one(gl.glGenFramebuffers), one(gl.glGenRenderbuffers), one(gl.glGenBuffers));
            let (w, h) = (upright.width as i32, upright.height as i32);
            let program = unsafe {
                (gl.glBindTexture)(TEXTURE, texture);
                // the same size on both sides, so the nearest point is the very same one
                for (k, v) in [(0x2801, 0x2600), (0x2800, 0x2600), (0x2802, 0x812F), (0x2803, 0x812F)] { (gl.glTexParameteri)(TEXTURE, k, v); }
                (gl.glTexImage2D)(TEXTURE, 0, 0x1908, w, h, 0, 0x1908, 0x1401, std::ptr::null());
                (gl.glBindRenderbuffer)(0x8D41, stencil);
                (gl.glRenderbufferStorage)(0x8D41, 0x8D48, w, h);
                (gl.glBindFramebuffer)(FRAME, frame);
                (gl.glFramebufferTexture2D)(FRAME, 0x8CE0, TEXTURE, texture, 0);
                (gl.glFramebufferRenderbuffer)(FRAME, 0x8D20, 0x8D41, stencil);
                if (gl.glCheckFramebufferStatus)(FRAME) != 0x8CD5 { return Err("no room for the upright picture".into()); }
                // each corner of the panel, and the place in the upright picture that belongs there
                let around = [(0f32, 0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                let v: Vec<f32> = [0, 1, 3, 2].iter().flat_map(|&i| { let (p, t) = (around[i], around[(i + quarters) % 4]); [p.0 * 2.0 - 1.0, p.1 * 2.0 - 1.0, t.0, t.1] }).collect();
                (gl.glBindBuffer)(BUFFER, corners);
                (gl.glBufferData)(BUFFER, size_of_val(&v[..]) as isize, v.as_ptr().cast(), 0x88E4);
                let program = (gl.glCreateProgram)();
                for (kind, text) in [(0x8B31, c"attribute vec4 a; varying vec2 t; void main() { gl_Position = vec4(a.xy, 0.0, 1.0); t = a.zw; }"), (0x8B30, c"precision mediump float; varying highp vec2 t; uniform sampler2D p; void main() { gl_FragColor = texture2D(p, t); }")] {
                    let s = (gl.glCreateShader)(kind);
                    (gl.glShaderSource)(s, 1, &text.as_ptr(), std::ptr::null());
                    (gl.glCompileShader)(s);
                    (gl.glAttachShader)(program, s);
                }
                (gl.glBindAttribLocation)(program, 0, c"a".as_ptr());
                (gl.glLinkProgram)(program);
                let mut ok = 0;
                (gl.glGetProgramiv)(program, 0x8B82, &mut ok);
                if ok == 0 { return Err("could not prepare turning the picture".into()); }
                program
            };
            UPRIGHT.set(frame);
            Ok(Self { gl, texture, program, corners, panel })
        }
        pub fn onto_panel(&self) {
            let gl = &self.gl;
            unsafe {
                (gl.glBindFramebuffer)(FRAME, 0);
                (gl.glViewport)(0, 0, self.panel.width as i32, self.panel.height as i32);
                for x in [0x0BE2, 0x0B44, 0x0B90, 0x0C11, 0x0B71] { (gl.glDisable)(x); } // blend, cull, stencil, scissor, depth
                (gl.glColorMask)(1, 1, 1, 1);
                (gl.glClear)(0x4000); // so that a chip that draws in tiles need not fetch the old picture
                (gl.glUseProgram)(self.program);
                (gl.glActiveTexture)(0x84C0);
                (gl.glBindTexture)(TEXTURE, self.texture);
                (gl.glBindBuffer)(BUFFER, self.corners);
                (gl.glDisableVertexAttribArray)(1);
                (gl.glEnableVertexAttribArray)(0);
                (gl.glVertexAttribPointer)(0, 4, 0x1406, 0, 16, std::ptr::null());
                (gl.glDrawArrays)(5, 0, 4);
                (gl.glBindBuffer)(BUFFER, 0);
                (gl.glUseProgram)(0);
            }
        }
    }
}

/// Times every picture that is copied to the graphics chip, since that happens while drawing.
mod uploads {
    use super::*;
    type Image = unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    type Part = unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    thread_local! { static REAL: Cell<(Option<Image>, Option<Part>)> = const { Cell::new((None, None)) }; static NS: Cell<u64> = const { Cell::new(0) }; }
    fn timed(f: impl FnOnce()) { let t = now(); f(); NS.with(|n| n.set(n.get() + now() - t)); }
    /// The renderer fills every new texture with zeros, and then draws or copies over all of it. That is a
    /// megabyte and more for nothing. Only the letters are kept in one that is filled bit by bit (512 by 512).
    unsafe extern "C" fn image(a: u32, b: i32, c: i32, d: i32, e: i32, f: i32, g: u32, h: u32, p: *const c_void) {
        let p = if (d, e) == (512, 512) { p } else { std::ptr::null() };
        timed(|| REAL.with(|r| (r.get().0.unwrap())(a, b, c, d, e, f, g, h, p)))
    }
    unsafe extern "C" fn part(a: u32, b: i32, c: i32, d: i32, e: i32, f: i32, g: u32, h: u32, p: *const c_void) { timed(|| REAL.with(|r| (r.get().1.unwrap())(a, b, c, d, e, f, g, h, p))) }
    pub fn watch(name: &CStr, f: *const c_void) -> Option<*const c_void> {
        if f.is_null() { return None; }
        REAL.with(|r| {
            let mut x = r.get();
            let mine = match name.to_bytes() {
                b"glTexImage2D" => { x.0 = Some(unsafe { std::mem::transmute::<*const c_void, Image>(f) }); image as *const c_void }
                b"glTexSubImage2D" => { x.1 = Some(unsafe { std::mem::transmute::<*const c_void, Part>(f) }); part as *const c_void }
                _ => return None,
            };
            r.set(x);
            Some(mine)
        })
    }
    pub fn take() -> u64 { NS.with(|n| n.replace(0)) }
}

struct Screen {
    out: Output,
    buffers: gbm::Surface<Framebuffer>,
    _device: gbm::Device<Card>,
    fence: Rc<RefCell<Option<OwnedFd>>>,
    modifiers: bool,
    upright: PhysicalSize,
    renderer: FemtoVGRenderer<OpenGLBackend>,
}
impl Screen {
    fn new() -> Result<Self, Error> {
        let out = Output::open()?;
        let size = out.size();
        let device = gbm::Device::new(out.card.clone())?;
        let format = gbm::Format::Xrgb8888;
        let buffers = device.create_surface::<Framebuffer>(size.width, size.height, format, gbm::BufferObjectFlags::SCANOUT | gbm::BufferObjectFlags::RENDERING)?;
        let window = RawWindowHandle::Gbm(GbmWindowHandle::new(std::ptr::NonNull::new(buffers.as_raw() as *mut c_void).ok_or("no surface")?));
        let display = RawDisplayHandle::Gbm(GbmDisplayHandle::new(std::ptr::NonNull::new(device.as_raw() as *mut c_void).ok_or("no device")?));
        let gl = unsafe { glutin::display::Display::new(display, glutin::display::DisplayApiPreference::Egl)? };
        // Mali refuses an XRGB surface with a config that has alpha
        let template = ConfigTemplateBuilder::new().with_transparency(false).with_alpha_size(0).build();
        let config = unsafe { gl.find_configs(template)? }.filter(|c| { let glutin::config::Config::Egl(e) = c; drm::buffer::DrmFourcc::try_from(e.native_visual()) == Ok(format) })
            .min_by_key(|c| c.num_samples()).ok_or("no matching OpenGL setup")?;
        let es2 = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(Some(Version { major: 2, minor: 0 }))).build(Some(window));
        let context = unsafe { gl.create_context(&config, &es2)? };
        let side = |n: u32| std::num::NonZeroU32::new(n).ok_or("empty display");
        let surface = unsafe { gl.create_window_surface(&config, &SurfaceAttributesBuilder::<WindowSurface>::new().build(window, side(size.width)?, side(size.height)?))? };
        let context = context.make_current(&surface)?;
        let find = |n: &CStr| gl.get_proc_address(n);
        let text = find(c"glGetString");
        if !text.is_null() {
            let s = unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn(u32) -> *const std::ffi::c_char>(text)(0x1F01) };
            if !s.is_null() { perf::gpu_name(&unsafe { CStr::from_ptr(s) }.to_string_lossy()); }
        }
        let f = [find(c"eglCreateSyncKHR"), find(c"eglDestroySyncKHR"), find(c"eglDupNativeFenceFDANDROID")];
        let glutin::display::RawDisplay::Egl(display) = gl.raw_display();
        let names = find(c"eglQueryString");
        let native = !names.is_null() && {
            let s = unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn(egl::Display, i32) -> *const std::ffi::c_char>(names)(display, 0x3055) };
            !s.is_null() && unsafe { CStr::from_ptr(s) }.to_string_lossy().contains("EGL_ANDROID_native_fence_sync")
        };
        let fences = (!f.iter().any(|f| f.is_null()) && native).then(|| unsafe {
            egl::Fences { display, create: std::mem::transmute::<*const c_void, egl::Create>(f[0]), destroy: std::mem::transmute::<*const c_void, egl::Destroy>(f[1]), dup: std::mem::transmute::<*const c_void, egl::Dup>(f[2]) }
        });
        eprintln!("display {}x{}, {:.2} Hz, fences {}", size.width, size.height, 1e9 / out.period() as f64, if fences.is_some() { "yes" } else { "no" });
        let fence = Rc::new(RefCell::new(None));
        let finish = unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn()>(find(c"glFinish")) };
        let quarters = std::env::var("SLINT_KMS_ROTATION").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) / 90 % 4;
        let upright = if quarters % 2 == 0 { size } else { PhysicalSize::new(size.height, size.width) };
        let turn = turn::Turn::new(&find, size, upright, quarters)?;
        let renderer = FemtoVGRenderer::new(Gl { turn, context, surface, fences, finish, fence: fence.clone() })?;
        let modifiers = drm::Device::get_driver_capability(&out.card, drm::DriverCapability::AddFB2Modifiers).is_ok_and(|v| v != 0);
        Ok(Self { out, buffers, _device: device, fence, modifiers, upright, renderer })
    }
    fn draw(&self) -> Result<Buffer, Error> {
        let _ = self.renderer.render_transformed(0.0, (0.0, 0.0), self.upright)?;
        let mut b = unsafe { self.buffers.lock_front_buffer()? };
        if b.userdata().is_none() {
            use drm::control::FbCmd2Flags;
            let fb = if self.modifiers && b.modifier() != gbm::Modifier::Invalid { self.out.card.add_planar_framebuffer(&b, FbCmd2Flags::MODIFIERS)? } else { self.out.card.add_planar_framebuffer(&Plain(&b), FbCmd2Flags::empty())? };
            b.set_userdata(Framebuffer(fb, self.out.card.clone()));
        }
        Ok(b)
    }
}

// ---- window and event loop -------------------------------------------------------------------

struct Adapter { window: Window, screen: Screen, redraw: Cell<bool> }
impl WindowAdapter for Adapter {
    fn window(&self) -> &Window { &self.window }
    fn size(&self) -> PhysicalSize { self.screen.upright }
    fn renderer(&self) -> &dyn Renderer { &self.screen.renderer }
    fn request_redraw(&self) { self.redraw.set(true); }
}

type Call = Box<dyn FnOnce() + Send>;
struct Mail { calls: Mutex<Vec<Call>>, wake: OwnedFd, quit: AtomicBool }
struct Proxy(Arc<Mail>);
impl Proxy { fn ring(&self) { let one = 1u64; unsafe { libc::write(self.0.wake.as_raw_fd(), (&raw const one).cast(), 8); } } }
impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), i_slint_core::api::EventLoopError> { self.0.quit.store(true, Ordering::Release); self.ring(); Ok(()) }
    fn invoke_from_event_loop(&self, f: Call) -> Result<(), i_slint_core::api::EventLoopError> { self.0.calls.lock().unwrap().push(f); self.ring(); Ok(()) }
}

pub struct Kms { start: u64, /// what Slint takes for now: the moment the picture being drawn will be seen
    clock: Cell<u64>, adapter: RefCell<Option<Rc<Adapter>>>, mail: Arc<Mail> }
impl Kms {
    pub fn install() -> Result<(), PlatformError> {
        let wake = unsafe { OwnedFd::from_raw_fd(libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC)) };
        let k = Kms { start: now(), clock: Cell::new(0), adapter: RefCell::default(), mail: Arc::new(Mail { calls: Mutex::default(), wake, quit: AtomicBool::new(false) }) };
        i_slint_core::platform::set_platform(Box::new(k)).map_err(|e| PlatformError::Other(e.to_string()))
    }
    fn aim(&self, at: u64) { let t = at.saturating_sub(self.start); if t > self.clock.get() { self.clock.set(t); } }
}
impl Platform for Kms {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let screen = Screen::new().map_err(|e| PlatformError::Other(e.to_string()))?;
        let a = Rc::<Adapter>::new_cyclic(|w: &std::rc::Weak<Adapter>| Adapter { window: Window::new(w.clone()), screen, redraw: Cell::new(true) });
        a.window.dispatch_event_with_result(WindowEvent::ScaleFactorChanged { scale_factor: crate::models::scale() })?;
        *self.adapter.borrow_mut() = Some(a.clone());
        Ok(a)
    }
    fn duration_since_start(&self) -> Duration { self.aim(now()); Duration::from_nanos(self.clock.get()) }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Proxy(self.mail.clone()))) }
    fn run_event_loop(&self) -> Result<(), PlatformError> { self.run().map_err(|e| PlatformError::Other(e.to_string())) }
}

/// A buffer that is drawn and not yet free again, with the first press it answers.
struct Drawn { id: u64, #[allow(dead_code)] buffer: Buffer, press: Option<u64>, began: u64, fence: Option<OwnedFd> }

impl Kms {
    fn run(&self) -> Result<(), Error> {
        let a = self.adapter.borrow().clone().ok_or("no window")?;
        let out = &a.screen.out;
        quiet_console();
        let mut touch = Touch::new(self.start)?;
        let slot = Arc::new((Mutex::new(Slot::default()), Condvar::new()));
        { let (c, p, s) = (out.card.clone(), out.crtc, slot.clone()); std::thread::Builder::new().name("panel".into()).spawn(move || poster(c, p, s))?; }
        let mut pace = Pace::new(out.period());
        let (mut held, mut shown, mut count, mut again): (Vec<Drawn>, Option<u64>, u64, bool) = (Vec::new(), None, 0, false);

        let trace = std::path::Path::new("/run/thingrevived/trace").exists();
        while !self.mail.quit.load(Ordering::Acquire) {
            touch.read(&a.window)?;
            i_slint_core::platform::update_timers_and_animations();
            for f in std::mem::take(&mut *self.mail.calls.lock().unwrap()) { f(); }

            // what the GPU has finished
            for d in &mut held {
                if let Some(t) = d.fence.as_ref().and_then(signalled) { let g = t.saturating_sub(d.began); pace.gpu.add(g); perf::gpu(g); d.fence = None; }
            }
            let t = now();
            // while something moves there is a second drawing even if nothing has changed since the first
            let moving = a.redraw.get() || a.window.has_active_animations() || (pace.drawn == 1 && again);
            let (posted, queued) = { let s = slot.0.lock().unwrap(); (s.posted.is_some(), s.newest.is_some()) };
            // the first drawing starts as soon as the last picture is up, the second about halfway to the next refresh
            let at = if !moving || !a.screen.buffers.has_free_buffers() { None }
                else if shown.is_none() || (!posted && !queued) || (!posted && pace.drawn == 0) { Some(t) }
                else if posted { None } else { pace.second(t) };

            if at.is_some_and(|at| at <= t) {
                let running = pace.running(t);
                let first = pace.drawn == 0;
                again = first && pace.moving();
                a.redraw.set(false);
                self.aim(if running { pace.refresh + pace.period } else { t + pace.period });
                i_slint_core::platform::update_timers_and_animations();
                let press = perf::take_input();
                if trace { eprintln!("trace {:.1} draw {count} press {:?} first {first} running {running}", t as f64 / 1e6, press.map(|p| p as f64 / 1e6)); }
                uploads::take();
                // cards and rows that are new wait for the next drawing once this one has taken so long
                i_slint_renderer_femtovg::set_layer_deadline(Some(std::time::Instant::now() + std::time::Duration::from_micros(3500)));
                let buffer = a.screen.draw()?;
                let ended = now();
                let fence = a.screen.fence.borrow_mut().take();
                pace.cpu.add(ended - t);
                perf::drawn(ended - t, uploads::take());
                pace.drawn += 1;
                count += 1;
                let fb = buffer.userdata().ok_or("no framebuffer")?.0;
                if shown.is_none() {
                    out.card.set_crtc(out.crtc, Some(fb), (0, 0), &[out.connector], Some(out.mode))?;
                    shown = Some(count);
                } else {
                    let last = !first || pace.second(ended).is_none();
                    let mut s = slot.0.lock().unwrap();
                    s.deadline = if running && (!first || !last) { pace.deadline() } else { 0 };
                    s.push(Ready { id: count, fb, fence: fence.as_ref().and_then(|f| f.try_clone().ok()), last });
                    drop(s);
                    slot.1.notify_one();
                }
                held.push(Drawn { id: count, buffer, press, began: ended, fence });
                tidy(&mut held, &slot, shown);
                continue;
            }

            let timer = i_slint_core::platform::duration_until_next_timer_update().map(|d| d.as_nanos() as u64);
            let rest = touch.glass.due().map(|d| d.saturating_sub(t));
            let pause = [at.map(|at| at - t), timer, rest].into_iter().flatten().min();
            let mut fds = [out.card.as_fd().as_raw_fd(), touch.fd(), self.mail.wake.as_raw_fd()].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
            let ts = pause.map(|n| libc::timespec { tv_sec: (n / 1_000_000_000) as _, tv_nsec: (n % 1_000_000_000) as _ });
            unsafe { libc::ppoll(fds.as_mut_ptr(), 3, ts.as_ref().map_or(std::ptr::null(), |t| t), std::ptr::null()) };
            if fds[2].revents != 0 { let mut b = 0u64; unsafe { libc::read(fds[2].fd, (&raw mut b).cast(), 8) }; }
            if fds[0].revents != 0 {
                for e in out.card.receive_events()? {
                    let Event::PageFlip(e) = e else { continue };
                    let moving = a.redraw.get() || a.window.has_active_animations();
                    let id = {
                        let mut s = slot.0.lock().unwrap();
                        // a drawing that came too late would now be behind; a new one follows at once
                        if moving { s.newest = None; s.spare = None; }
                        s.posted.take()
                    };
                    slot.1.notify_one();
                    let mut at = e.duration.as_nanos() as u64;
                    if now().abs_diff(at) > 1_000_000_000 { at = now(); } // a display without its own clock
                    // presses answered by drawings that were passed over count for this one
                    let press = held.iter_mut().filter(|d| Some(d.id) <= id).filter_map(|d| d.press.take()).min();
                    let missed = pace.refreshed(at, moving);
                    if trace { eprintln!("trace {:.1} shown {id:?} moving {moving} press {:?}", at as f64 / 1e6, press.map(|p| p as f64 / 1e6)); }
                    perf::shown(at, pace.period, press, missed);
                    shown = id.or(shown);
                    tidy(&mut held, &slot, shown);
                }
            }
        }
        slot.0.lock().unwrap().quit = true;
        slot.1.notify_one();
        Ok(())
    }
}

/// Gives back every buffer that is neither on the panel nor waiting for it.
fn tidy(held: &mut Vec<Drawn>, slot: &(Mutex<Slot>, Condvar), shown: Option<u64>) {
    let newest = held.last().map(|d| d.id);
    let s = slot.0.lock().unwrap();
    let mut carry = None;
    for d in held.iter_mut() {
        let keep = shown == Some(d.id) || s.holds(d.id) || newest == Some(d.id);
        if !keep { carry = [carry, d.press.take()].into_iter().flatten().min(); }
        else if shown != Some(d.id) { d.press = [carry.take(), d.press].into_iter().flatten().min(); }
    }
    held.retain(|d| shown == Some(d.id) || s.holds(d.id) || newest == Some(d.id));
}

/// When the GPU finished, once it has.
fn signalled(f: &OwnedFd) -> Option<u64> {
    #[repr(C)] #[derive(Default)] struct Fence { obj: [u8; 32], driver: [u8; 32], status: i32, flags: u32, at: u64 }
    #[repr(C)] struct Info { name: [u8; 32], status: i32, flags: u32, count: u32, pad: u32, list: u64 }
    if !wait(f.as_raw_fd(), 0) { return None; }
    let mut one = [Fence::default(), Fence::default(), Fence::default(), Fence::default()];
    let mut i = Info { name: [0; 32], status: 0, flags: 0, count: 4, pad: 0, list: one.as_mut_ptr() as u64 };
    let r = unsafe { libc::ioctl(f.as_raw_fd(), 0xC038_3E04u32 as _, &mut i) };
    if r < 0 { return Some(now()); }
    one.iter().take(i.count as usize).map(|f| f.at).max().filter(|t| *t > 0).or_else(|| Some(now()))
}

/// Keeps the kernel's text screen from drawing, and its keyboard from typing into nothing.
fn quiet_console() {
    if let Ok(t) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty0") { unsafe { libc::ioctl(t.as_raw_fd(), 0x4B3A, 1); libc::ioctl(t.as_raw_fd(), 0x4B45, 4); } }
}

// ---- touch -----------------------------------------------------------------------------------

struct Open;
impl input::LibinputInterface for Open {
    fn open_restricted(&mut self, path: &std::path::Path, flags: i32) -> Result<OwnedFd, i32> {
        use std::os::unix::fs::OpenOptionsExt;
        let mode = flags & libc::O_ACCMODE;
        std::fs::OpenOptions::new().custom_flags(flags).read(mode != libc::O_WRONLY).write(mode != libc::O_RDONLY).open(path).map(Into::into).map_err(|e| e.raw_os_error().unwrap_or(libc::EIO))
    }
    fn close_restricted(&mut self, _: OwnedFd) {}
}

/// Lifting a finger comes without a place; src/touch.rs knows the last one.
struct Touch { lib: input::Libinput, glass: Glass }
impl Touch {
    fn new(start: u64) -> Result<Self, Error> {
        let mut lib = input::Libinput::new_with_udev(Open);
        lib.udev_assign_seat("seat0").map_err(|_| "no input devices")?;
        crate::touch::START.store(start, Ordering::Relaxed);
        Ok(Self { lib, glass: Glass::default() })
    }
    fn fd(&self) -> i32 { self.lib.as_raw_fd() }
    fn read(&mut self, w: &Window) -> Result<(), Error> {
        use i_slint_core::input::TouchPhase::{Cancelled, Ended, Moved, Started};
        self.lib.dispatch()?;
        let s = w.size().to_logical(w.scale_factor());
        for e in &mut self.lib {
            let input::Event::Touch(e) = e else { continue };
            let place = |e: &dyn TouchEventPosition| LogicalPosition::new(e.x_transformed(s.width as u32) as f32, e.y_transformed(s.height as u32) as f32);
            let (slot, us, at, phase) = match &e {
                TouchEvent::Down(e) => (e.slot(), e.time_usec(), Some(place(e)), Started),
                TouchEvent::Motion(e) => (e.slot(), e.time_usec(), Some(place(e)), Moved),
                TouchEvent::Up(e) => (e.slot(), e.time_usec(), None, Ended),
                TouchEvent::Cancel(e) => (e.slot(), e.time_usec(), None, Cancelled),
                _ => continue,
            };
            perf::input();
            self.glass.event(w, slot.unwrap_or(0), phase, at.unwrap_or_default(), us * 1000);
        }
        self.glass.rest(w, now());
        Ok(())
    }
}
