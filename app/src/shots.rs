//! Test build only: runs the real app against stand-in services with no display and saves what it
//! draws. `THINGREVIVED_SHOTS` is the output folder. Uses the software renderer, so pictures show
//! layout and state, never speed.
use crate::bt::{avrcp, BtEvent};
use crate::input::Input;
use crate::touch::{tick, Glass};
use i_slint_core::input::TouchPhase;
use crate::{app, models, App, MainWindow, Page, Sheet};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Global, LogicalPosition, Model, Rgb8Pixel};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub type Event = Box<dyn FnOnce() + Send>;
struct Headless { window: Rc<MinimalSoftwareWindow>, start: Instant, tx: Sender<Event> }
pub struct Proxy(pub std::sync::Mutex<Sender<Event>>);
impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
    fn invoke_from_event_loop(&self, e: Event) -> Result<(), slint::EventLoopError> { self.0.lock().unwrap().send(e).map_err(|_| slint::EventLoopError::EventLoopTerminated) }
}
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Proxy(std::sync::Mutex::new(self.tx.clone())))) }
}

struct Rig { window: Rc<MinimalSoftwareWindow>, rx: Receiver<Event>, out: std::path::PathBuf, app: MainWindow, n: u32, failed: u32, misfits: u32 }
impl Rig {
    fn run(&self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            while let Ok(e) = self.rx.try_recv() { e(); }
            slint::platform::update_timers_and_animations();
            let mut b = vec![Rgb8Pixel::default(); 800 * 480];
            self.window.draw_if_needed(|r| { r.render(&mut b, 800); });
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    fn turn(&self) {
        std::thread::sleep(Duration::from_millis(8));
        while let Ok(e) = self.rx.try_recv() { e(); }
        slint::platform::update_timers_and_animations();
    }
    fn until(&self, what: &str, ok: impl Fn(&App) -> bool) -> bool {
        for _ in 0..100 { if ok(&self.a()) { return true; } self.run(60); }
        eprintln!("FAILED: timed out waiting for {what}");
        false
    }
    fn a(&self) -> App<'_> { App::get(&self.app) }
    fn check(&mut self, what: &str, ok: impl Fn(&App) -> bool) { if self.until(what, ok) { println!("ok      {what}"); } else { println!("FAILED  {what}"); self.failed += 1; } }
    fn shot(&mut self, name: &str) {
        self.run(700);
        let mut b = vec![Rgb8Pixel::default(); 800 * 480];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| { r.render(&mut b, 800); });
        self.n += 1;
        let over = { let a = self.a(); a.get_note_shown() || a.get_toast_shown() || a.get_volume_shown() || !a.get_call().is_empty() || a.get_quick() || a.get_sheet() != Sheet::None || a.get_keyboard() };
        let (mut bad, short) = crate::fit::look(self.app.window(), models::scale(), over);
        // what scrolls away is cut off at the top, as it should be
        if name.ends_with("-scrolled") { bad.retain(|b| !b.ends_with("doesn't fit where it is")); }
        for b in &bad { println!("FIT     {name}: {b}"); }
        if !short.is_empty() { println!("short   {name}: {}", short.join(" | ")); }
        self.misfits += bad.len() as u32;
        let f = std::fs::File::create(self.out.join(format!("{:02}-{name}.png", self.n))).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), 800, 480);
        e.set_color(png::ColorType::Rgb);
        let raw: Vec<u8> = b.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        e.write_header().unwrap().write_image_data(&raw).unwrap();
    }
    /// A finger that goes through these places, one every 8 ms, after resting for so long on the first.
    fn finger(&self, rest: u64, way: &[(f32, f32)]) {
        let (w, mut g) = (self.app.window(), Glass::default());
        let at = |p: &(f32, f32)| LogicalPosition::new(p.0, p.1);
        g.event(w, 0, TouchPhase::Started, at(&way[0]), tick());
        for _ in 0..rest / 8 { self.run(8); g.rest(w, tick()); }
        // the pictures made here take long enough to turn a flick into a slow push, so there are none meanwhile
        for p in &way[1..] { self.turn(); g.event(w, 0, TouchPhase::Moved, at(p), tick()); }
        self.turn();
        g.event(w, 0, TouchPhase::Ended, LogicalPosition::default(), tick());
    }
    fn tap(&self, x: f32, y: f32) { self.finger(40, &[(x, y)]); self.run(60); }
    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        self.finger(0, &(0..=16).map(|i| i as f32 / 16.0).map(|k| (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)).collect::<Vec<_>>());
        self.run(400);
    }
    /// The middle of a part of the player, or of a key.
    fn at(&self, what: &str) -> (f32, f32) {
        let ((w, h), cover, knob) = (models::window(), models::cover(), models::KNOB / models::scale());
        let (cx, cw) = (cover + 36.0, w - cover - 36.0 - knob);
        let gap = (cw + 10.0 - 266.0) / 4.0;
        let from = |x: f32| (cx - 10.0 + x, h - 108.0);
        match what {
            "shuffle" => from(24.0), "prev" => from(72.0 + gap), "play" => from(133.0 + 2.0 * gap), "next" => from(194.0 + 3.0 * gap), "repeat" => from(242.0 + 4.0 * gap),
            "bar" => (cx + cw / 2.0, h - 177.0),
            "like" => (36.0, h - 36.0), "lyrics" => (96.0, h - 36.0), "queue" => (156.0, h - 36.0), "radio" => (216.0, h - 36.0),
            "from" => (cx + 30.0, 44.0), "artist" => (cx + 30.0, h - 207.0),
            key => {
                let high = (h - models::BELOW / models::scale()).min(216.0);
                let caps = self.a().get_keys();
                let c = (0..caps.row_count()).filter_map(|i| caps.row_data(i)).find(|c| c.label == key || (!c.kind.is_empty() && c.kind == key)).unwrap_or_else(|| panic!("no key {key}"));
                (8.0 + (c.x + c.w / 2.0) * (w - 32.0) / 10.0, h - high + 6.0 + (c.row as f32 + 0.5) * (high - 10.0) / 4.0)
            }
        }
    }
    fn touch(&self, what: &str) { let (x, y) = self.at(what); self.tap(x, y); }
    fn input(&self, i: Input) { app::input(i); self.run(80); }
    fn bt(&self, e: BtEvent) { app::ui(move |s| s.sim(e)); self.run(40); }
}

/// A paired phone, whose app connects.
pub fn phone_link() {
    app::ui(|s| s.sim(BtEvent::Phone(Some("My phone".into()))));
    let (tx, rx) = channel();
    std::thread::spawn(move || for e in rx { app::ui(move |s| s.sim(e)); });
    crate::bt::app_over_tcp(std::env::var("THINGREVIVED_PHONE").unwrap(), tx);
}
/// A song is on, and there is a town for the weather.
#[cfg(feature = "bench")]
pub fn ready(_: &MainWindow) {
    app::ui(|s| {
        s.sim(BtEvent::MediaLink(true));
        s.sim(BtEvent::Media(avrcp::Event::Song(avrcp::Song { title: "Paper Lanterns".into(), artist: "Ada Fenn".into(), album: "Field Days".into(), duration_ms: 214_000, art_handle: String::new() })));
        s.sim(BtEvent::Media(avrcp::Event::Position(41_000, 214_000, true)));
        s.live_in(crate::settings::Place { name: "Lakeside, Ohio".into(), lat: 41.5, lon: -82.7 });
    });
}

/// Has the phone do or say something.
/// `n` notifications on the phone, the first of them long.
fn waiting(n: usize) {
    let now = jiff::Timestamp::now().as_millisecond();
    let some = [("org.messages", "Messages", "Mara Okoye", "Running ten minutes late, save me a seat by the window"), ("org.mail", "Mail", "Lakeside Pavilion", "Your tickets for Saturday. Doors open at seven, and the band is on at eight"), ("org.calendar", "Calendar", "Dentist", "Tomorrow at 9:30"), ("org.news", "Morning Paper", "Snow until Sunday", "Up to six inches along the lake")];
    let l: Vec<serde_json::Value> = (0..n).map(|i| { let (from, app, title, text) = some[i % 4]; let long = "I am on the way now, but the road along the lake is closed and everybody goes around through the town. ".repeat(6);
        serde_json::json!({ "key": format!("k{i}"), "from": from, "app": app, "title": if i == 0 { "Mara Okoye".to_string() } else if i < some.len() { title.to_string() } else { format!("{title} {i}") }, "text": if i == 0 { long } else { text.to_string() }, "at": now - [20_000, 300_000, 7_200_000, 90_000_000, 400_000_000][i % 5] }) }).collect();
    phone(serde_json::json!({ "set": { "notes": l } }));
    phone(serde_json::json!({ "news": "notes", "count": n }));
}
fn phone(v: serde_json::Value) -> String {
    let a: ureq::Agent = ureq::Agent::config_builder().build().into();
    let at = std::env::var("THINGREVIVED_PHONE_CONTROL").unwrap();
    a.post(&at).send(v.to_string().as_str()).ok().and_then(|mut r| r.body_mut().read_to_string().ok()).unwrap_or_default()
}

fn press(r: &Rig) { r.input(Input::Press(true)); r.input(Input::Press(false)); }

/// The stand-in services: how fast they are, and what they get wrong.
fn mock(what: &str) { let a: ureq::Agent = ureq::Agent::config_builder().build().into(); let _ = a.get(format!("{}/{what}", std::env::var("THINGREVIVED_MOCK").unwrap())).call(); }

/// What is done in Spotify itself, on this phone and on a speaker.
fn on_the_phone(r: &mut Rig) {
    use serde_json::json;
    // done in Spotify on the phone: its player tells at once, and Spotify's service learns of it later
    let here = |title: &str, by: &str, on: bool, at: u32, length: u32, away: bool| { phone(json!({"news": "playing", "app": "Spotify", "title": title, "artist": by, "album": "", "length": length, "on": on, "away": away, "seek": true, "at": at, "cover": 0})); };
    let secs = |a: &App| { let e = a.get_elapsed().to_string(); let (m, s) = e.split_once(':').unwrap(); m.parse::<u32>().unwrap() * 60 + s.parse::<u32>().unwrap() };
    mock("done?device=phone&track=0&ms=41000&playing=1"); here("Paper Lanterns", "Ada Fenn", true, 41_000, 214_000, false);
    r.run(1500);
    r.check("a song on the phone plays", |a| a.get_title() == "Paper Lanterns" && a.get_playing());
    r.run(9000); // long enough for the last question to Spotify to be old
    for (what, on, late) in [("pause", false, 2.5), ("play", true, 2.5), ("pause", false, 0.2)] {
        mock(&format!("done?playing={}&late={late}", on as u8)); here("Paper Lanterns", "Ada Fenn", on, 52_000, 214_000, false);
        let t = Instant::now(); while r.a().get_playing() != on && t.elapsed() < Duration::from_secs(20) { r.run(20); }
        let took = t.elapsed().as_millis();
        r.check(&format!("{what} on the phone shows at once ({took} ms)"), |a| a.get_playing() == on && took < 500);
        let mut stays = true; for _ in 0..60 { r.run(60); stays &= r.a().get_playing() == on; }
        r.check("and stays, though Spotify's service still says otherwise for a while", |_| stays);
    }
    mock("done?ms=120000&late=1.5"); here("Paper Lanterns", "Ada Fenn", false, 120_000, 214_000, false); r.run(300);
    r.check("moved along on the phone", |a| secs(a) == 120); r.run(2500);
    r.check("it stays there", |a| secs(a) == 120 && !a.get_playing());
    mock("done?playing=1"); here("Paper Lanterns", "Ada Fenn", true, 120_000, 214_000, false); r.run(6000);
    // t1 is by Rook & Wren
    mock("done?track=1&ms=0&playing=1&late=2"); here("Harbour Lights", "Rook & Wren", true, 0, 157_919, false);
    let t = Instant::now(); while r.a().get_title() != "Harbour Lights" && t.elapsed() < Duration::from_secs(20) { r.run(20); }
    let took = t.elapsed().as_millis();
    r.check(&format!("the next song on the phone ({took} ms)"), |a| took < 3500 && a.get_title() == "Harbour Lights" && a.get_playing());
    r.run(3000);
    r.check("stays too", |a| a.get_title() == "Harbour Lights" && a.get_playing() && secs(a) < 9);
    // it moves to a speaker: the phone says paused first, and then where it is
    mock("done?device=speaker"); here("Harbour Lights", "Rook & Wren", false, 6_000, 157_919, false); r.run(200);
    here("Harbour Lights", "Rook & Wren", true, 6_200, 157_919, true); r.run(1500);
    r.check("a song that moves to a speaker goes on", |a| a.get_playing() && a.get_device_name() == "Kitchen speaker");
    r.run(3000);
    mock("done?playing=0");
    let t = Instant::now(); while r.a().get_playing() && t.elapsed() < Duration::from_secs(20) { r.run(20); }
    let took = t.elapsed().as_millis();
    r.check(&format!("a pause on the speaker, which the phone says nothing of ({took} ms)"), |a| took < 5500 && !a.get_playing());
    mock("done?track=0&ms=41000&playing=1");
    r.run(5000);
}

pub fn run() {
    let (tx, rx) = channel();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: models::scale() });
    window.set_size(slint::PhysicalSize::new(800, 480));
    slint::platform::set_platform(Box::new(Headless { window: window.clone(), start: Instant::now(), tx })).unwrap();
    let w = MainWindow::new().unwrap();
    w.show().unwrap();
    app::start(&w, false);
    let out = std::path::PathBuf::from(std::env::var("THINGREVIVED_SHOTS").unwrap_or_else(|_| "shots".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Rig { window, rx, out, app: w, n: 0, failed: 0, misfits: 0 };

    // first start, over a link as thin and unreliable as Bluetooth can be
    let link = |rate: u32, loss: f32| mock(&format!("slow?rate={rate}&loss={loss}"));
    link(120_000, 0.3);
    r.bt(BtEvent::Phone(None));
    r.shot("pair");
    r.bt(BtEvent::Confirm("My phone".into(), "482 913".into()));
    r.shot("pair-code");
    r.bt(BtEvent::PairingOver);
    r.bt(BtEvent::Phone(Some("My phone".into())));
    r.check("after pairing it waits for the phone app", |a| a.get_step() == crate::SetupStep::Connecting && a.get_setup_note().contains("ThingRevived app"));
    r.shot("open-app");
    phone_link();
    r.check("the app connects, and linking happens on the phone", |a| a.get_step() == crate::SetupStep::Link && a.get_app_on());
    r.shot("link-on-phone");
    r.check("agreeing on the phone finishes the setup", |a| a.get_linked() && a.get_page() == Page::Home);
    r.check("the phone's battery and time zone arrive", |a| a.get_phone_battery() == 80 && !a.get_clock().is_empty());

    // home, weather
    let song = avrcp::Song { title: "Paper Lanterns".into(), artist: "Ada Fenn".into(), album: "Field Days".into(), duration_ms: 214_000, art_handle: String::new() };
    r.bt(BtEvent::MediaLink(true));
    r.bt(BtEvent::Media(avrcp::Event::Song(song)));
    r.bt(BtEvent::Media(avrcp::Event::Position(41_000, 214_000, true)));
    r.check("home has five shelves", |a| slint::Model::row_count(&a.get_shelves()) == 5);
    let t = Instant::now();
    let first = |a: &App| a.get_shelves().row_data(0).is_some_and(|s| (0..5).all(|i| s.cards.row_data(i).is_some_and(|c| c.has_art)));
    let mut lyrics = None;
    while !first(&r.a()) && t.elapsed() < Duration::from_secs(40) { r.run(50); if r.a().get_line_count() > 0 { lyrics.get_or_insert(t.elapsed().as_secs_f32()); } }
    println!("        first shelf complete after {:.1} s, lyrics after {:.1} s", t.elapsed().as_secs_f32(), lyrics.unwrap_or(99.0));
    r.check("lyrics don't wait behind the covers", |_| lyrics.is_some_and(|l| l < 4.0));
    r.check("every cover on screen arrives over a thin link that drops", first);
    link(0, 0.0);
    if let Ok(which) = std::env::var("GALLERY") { return gallery(&mut r, &which); }
    if std::env::var_os("PHONE").is_some() { r.a().set_player_open(true); on_the_phone(&mut r); println!("{} failed", r.failed); std::process::exit(i32::from(r.failed > 0)); }
    let row = |a: &App, k: &str| (0..a.get_settings().row_count()).find(|i| a.get_settings().row_data(*i).is_some_and(|r| r.key == k)).unwrap() as i32;
    let value = |a: &App, k: &str| a.get_settings().row_data(row(a, k) as usize).unwrap().value.to_string();
    // QUICK=1 goes straight to what a finger does on Home
    if std::env::var_os("QUICK").is_none() {
    r.check("the playing song is shown", |a| a.get_title() == "Paper Lanterns" && a.get_playing() && a.get_has_cover());
    r.check("the clock is set", |a| !a.get_clock().is_empty());
    r.run(1500);
    r.shot("home");
    for _ in 0..3 { r.input(Input::Knob(1)); }
    r.check("the knob moves through the shelf", |a| a.get_home_card() == 3 && a.get_knob_mode());
    r.shot("home-knob");

    // player
    r.a().set_player_open(true);
    r.run(500);
    r.shot("player");
    r.touch("play");
    r.check("pause answers at once", |a| !a.get_playing());
    r.run(1800);
    r.check("Spotify agrees it is paused", |a| !a.get_playing());
    r.touch("play");
    r.check("play answers at once", |a| a.get_playing());
    r.touch("shuffle");
    r.check("shuffle", |a| a.get_shuffle());
    r.touch("repeat");
    r.check("repeat all", |a| a.get_repeat() == "context");
    r.touch("repeat");
    r.check("repeat one", |a| a.get_repeat() == "track");
    let liked = r.a().get_liked();
    r.touch("like");
    r.check("like", move |a| a.get_liked() != liked);
    r.run(1600);
    r.check("choices survive the next update", |a| a.get_shuffle() && a.get_repeat() == "track");
    r.shot("player-modes");
    r.input(Input::Knob(2));
    r.check("the knob changes volume", |a| a.get_volume_shown() && a.get_volume() == 48);
    r.shot("volume");
    r.touch("bar");
    r.check("seek", |a| a.get_progress() > 0.45 && a.get_progress() < 0.56);

    // the knob reaches every button of the player
    r.input(Input::Press(true)); r.run(600); r.input(Input::Press(false));
    r.check("holding the knob picks buttons", |a| a.get_player_sel() == "play" && a.get_playing());
    r.input(Input::Knob(2));
    r.check("turning it moves along them, not the volume", |a| a.get_player_sel() == "repeat" && a.get_volume() == 48);
    r.shot("player-knob");
    press(&r);
    r.check("a press uses the button", |a| a.get_repeat() == "off");
    r.input(Input::Knob(3));
    press(&r);
    r.check("the queue opens from the knob", |a| a.get_sheet() == Sheet::Queue && a.get_player_sel().is_empty());
    r.input(Input::Back); r.a().set_knob_mode(false); r.run(400);

    // lyrics
    r.touch("lyrics");
    r.check("lyrics are synced", |a| a.get_lyrics_open() && a.get_lyrics_synced() && a.get_line_count() == 14);
    r.bt(BtEvent::Media(avrcp::Event::Position(44_000, 214_000, true)));
    r.check("the right line is lit", |a| a.get_line() == 5 || a.get_line() == 6);
    r.shot("lyrics");
    // other songs, with a lyrics service that is slow, then broken, then back
    let words = |wait: f32, fail: u32| mock(&format!("words?wait={wait}&fail={fail}"));
    let next = |r: &Rig, title: &str, artist: &str, ms: u32| { r.bt(BtEvent::Media(avrcp::Event::Song(avrcp::Song { title: title.into(), artist: artist.into(), album: String::new(), duration_ms: ms, art_handle: String::new() }))); };
    let empty = |a: &App| a.get_line_count() == 0 && a.get_lines().row_count() == 0;
    words(2.0, 0);
    next(&r, "Slow Tide - Rook Remix", "The Tin Harbour, Rook", 176_000);
    if empty(&r.a()) && r.a().get_lyrics_note() == "Looking for lyrics" && r.a().get_lyrics_title() == "Slow Tide - Rook Remix" { println!("ok      a new song takes the old lines away at once"); } else { println!("FAILED  a new song takes the old lines away at once"); r.failed += 1; }
    r.check("lyrics of another version are not shown", |a| empty(a) && a.get_lyrics_note() == "No lyrics for this song");
    words(0.0, 1);
    next(&r, "Paper Lanterns", "Ada Fenn", 216_000);
    r.run(2_000);
    r.check("a failure is not shown while it is asked again", |a| empty(a) && a.get_lyrics_note() == "Looking for lyrics");
    r.run(6_000);
    r.check("a longer failure is", |a| empty(a) && a.get_lyrics_note().contains("isn't answering"));
    r.shot("lyrics-failing");
    next(&r, "Paper Lanterns", "Ada Fenn", 212_000);
    r.run(500);
    words(0.0, 0);
    r.check("lyrics come by themselves once the service is back", |a| a.get_lyrics_synced() && a.get_line_count() == 14 && a.get_lines().row_count() == 14);
    next(&r, "Paper Lanterns", "Ada Fenn", 214_000);
    r.check("and return for the first song", |a| a.get_line_count() == 14);
    r.input(Input::Back);
    r.check("back closes lyrics", |a| !a.get_lyrics_open() && a.get_player_open());

    // queue and devices
    r.run(400);
    r.touch("queue");
    r.check("queue", |a| a.get_sheet() == Sheet::Queue && a.get_queue_count() > 5);
    r.run(600);
    r.shot("queue");
    r.input(Input::Back);
    r.a().invoke_open_sheet(Sheet::Devices);
    r.check("devices", |a| slint::Model::row_count(&a.get_devices()) == 3);
    r.shot("devices");
    r.a().invoke_pick_device("speaker".into());
    r.run(1800);
    r.check("music moves to the speaker", |a| a.get_device_name() == "Kitchen speaker" && a.get_sheet() == Sheet::None);
    r.a().invoke_next();
    r.check("next shows the coming song at once", |a| a.get_title() == "Harbour Lights");
    r.run(1500);
    r.check("and Spotify agrees", |a| a.get_title() == "Harbour Lights");

    // library
    r.a().invoke_go(Page::Library);
    r.check("playlists", |a| a.get_grid_count() == 50);
    r.run(1200);
    r.shot("library");
    for _ in 0..5 { r.drag((300.0, 300.0), (300.0, 90.0)); }
    r.shot("library-scrolled");
    r.a().invoke_near_end();
    r.check("more playlists load on scroll", |a| a.get_grid_count() == 63);
    r.a().invoke_pick_tab(1);
    r.check("albums", |a| a.get_grid_count() == 24);
    r.run(900);
    r.shot("albums");
    r.a().invoke_pick_tab(2);
    r.check("artists", |a| a.get_grid_count() == 11);
    r.run(900);
    r.shot("artists");
    r.a().invoke_pick_tab(3);
    r.check("liked songs", |a| a.get_track_count() == 50);
    r.run(900);
    r.shot("liked");
    r.a().invoke_pick_tab(1);
    r.run(100);
    r.a().invoke_open_card("spotify:album:al2".into());
    r.check("an album opens", |a| a.get_page() == Page::Detail && a.get_track_count() == 11);
    r.shot("album");
    r.a().invoke_play_track(2);
    r.run(1500);
    r.check("a song in it plays", |a| a.get_title() == "Slow Tide" && a.get_playing());
    r.input(Input::Back);
    r.check("back returns to the library", |a| a.get_page() == Page::Library && a.get_tab() == 1);
    r.a().invoke_open_card("spotify:playlist:pl1".into());
    r.check("a playlist opens", |a| a.get_track_count() == 50);
    r.a().invoke_tracks_near_end();
    r.check("long playlists keep loading", |a| a.get_track_count() == 100);
    r.run(700);
    r.shot("playlist");
    r.input(Input::Back);
    r.a().invoke_open_card("spotify:playlist:pl5".into());
    r.check("a playlist made by Spotify says why it is empty", |a| a.get_detail().sub == "Spotify" && !a.get_tracks_loading() && a.get_track_count() == 0 && a.get_tracks_note().contains("Press Play"));
    r.shot("spotify-playlist");
    r.a().invoke_play_context(false);
    r.run(1200);
    r.input(Input::Back);
    r.check("once it plays, it shows this song and the next ones", |a| a.get_page() == Page::Detail && a.get_track_count() == 13 && a.get_tracks().row_data(0).unwrap().current);
    r.shot("spotify-playlist-playing");
    let third = r.a().get_tracks().row_data(2).unwrap().title;
    r.a().invoke_play_track(2);
    r.run(1800);
    r.check("and a tap jumps to one of them", |a| a.get_title() == third && a.get_tracks().row_data(0).unwrap().title == third);
    r.input(Input::Back);
    r.a().invoke_open_card("spotify:artist:ar1".into());
    r.check("an artist opens", |a| a.get_detail_kind() == "Artist" && a.get_track_count() > 10);
    let song = |a: &App, i: usize| a.get_tracks().row_data(i).unwrap_or_default();
    r.check("with songs first, then the records", |a| song(a, 0).uri.starts_with("spotify:track:") && song(a, a.get_track_count() as usize - 1).artist == "Album");
    r.shot("artist");
    let second = r.a().get_tracks().row_data(1).unwrap().title;
    r.a().invoke_play_track(1);
    r.run(1800);
    r.check("a song of theirs plays when pressed", |a| a.get_title() == second && a.get_playing());
    let who = r.a().get_detail().title;
    r.check("the player says where it plays from", |a| a.get_source() == format!("From {who}").as_str() && a.get_source_open());
    r.a().set_player_open(true); r.run(600);
    r.shot("player-from-artist");
    // the names on the player open what they name
    r.a().invoke_go(Page::Home); r.run(200);
    r.a().invoke_open_card("spotify:playlist:pl3".into());
    r.check("a playlist to play from", |a| a.get_track_count() == 50);
    let list = r.a().get_detail().title;
    r.a().invoke_play_track(4);
    r.run(1800);
    r.a().set_player_open(true); r.run(600);
    r.check("a playlist is named on the player", |a| a.get_source() == format!("From {list}").as_str());
    r.shot("player-from-playlist");
    r.a().invoke_go(Page::Home); r.a().set_player_open(true); r.run(600);
    r.touch("from");
    r.check("a press on it opens the playlist", |a| !a.get_player_open() && a.get_page() == Page::Detail && a.get_detail().title == list && a.get_track_count() == 50);
    r.input(Input::Back);
    r.check("Back goes to the player again", |a| a.get_player_open() && a.get_page() == Page::Home);
    r.run(600);
    r.touch("artist");
    r.check("a song by two artists asks which", |a| a.get_sheet() == Sheet::People && a.get_people().row_count() == 2);
    r.shot("artists-sheet");
    let friend = r.a().get_people().row_data(1).unwrap();
    r.input(Input::Knob(1)); r.input(Input::Knob(1));
    press(&r);
    r.check("and opens that one, by the knob", |a| a.get_sheet() == Sheet::None && a.get_detail_kind() == "Artist" && a.get_detail().title == friend && a.get_detail().has_art && a.get_track_count() > 10);
    r.input(Input::Back);
    r.a().set_knob_mode(false);
    r.a().invoke_next(); r.run(1800);
    r.touch("artist");
    r.check("a song by one opens its artist at once", |a| !a.get_player_open() && a.get_detail_kind() == "Artist" && a.get_detail().title == a.get_artist() && a.get_track_count() > 10);
    r.input(Input::Back);
    r.run(600);
    let seed = r.a().get_title();
    r.touch("radio");
    r.check("songs like it open", |a| a.get_detail_kind() == "Songs like" && a.get_detail().title == seed && song(a, 0).title == seed && a.get_track_count() > 20 && !a.get_detail_can_save());
    r.check("by more than its own artist", |a| { let me = a.get_artist(); (0..a.get_track_count() as usize).filter(|i| !song(a, *i).artist.contains(me.as_str())).count() > 8 });
    r.check("with people's playlists last", |a| song(a, a.get_track_count() as usize - 1).artist == "Playlist");
    r.shot("songs-like");
    let third = r.a().get_tracks().row_data(2).unwrap().title;
    r.a().invoke_play_track(2); r.run(1800);
    r.check("they play in their order", |a| a.get_title() == third && a.get_source() == format!("From songs like {seed}").as_str());
    r.a().set_player_open(true); r.run(600);
    r.touch("from");
    r.check("and the player leads back to them", |a| a.get_detail_kind() == "Songs like" && a.get_detail().title == seed && a.get_track_count() > 20);
    let last = r.a().get_track_count() - 1;
    r.a().invoke_play_track(last);
    r.check("a playlist among them opens", |a| a.get_detail_kind() == "Playlist" && a.get_track_count() == 50);
    r.input(Input::Back);
    r.check("and Back goes to the songs", |a| a.get_detail_kind() == "Songs like");
    r.input(Input::Back); r.input(Input::Back);
    r.a().invoke_go(Page::Home);
    r.a().invoke_open_card("spotify:album:al2".into());
    r.check("an album to play from", |a| a.get_detail_kind() == "Album" && a.get_track_count() == 11);
    r.a().invoke_play_track(3); r.run(1800);
    let album = r.a().get_detail().title;
    r.a().invoke_go(Page::Home); r.a().set_player_open(true); r.run(600);
    r.check("an album is named on the player as it is", |a| a.get_source().is_empty() && a.get_album() == album && a.get_source_open());
    r.touch("from");
    r.check("and opens too", |a| a.get_detail_kind() == "Album" && a.get_detail().title == album && a.get_detail().has_art && a.get_track_count() == 11);

    // the Library's tabs by knob
    r.a().invoke_go(Page::Library); r.a().invoke_pick_tab(0); r.run(300);
    r.input(Input::Knob(-3));
    press(&r);
    r.check("the knob reaches the Library's tabs", |a| a.get_tab() == 1 && a.get_grid_sel() == -3);

    // search, typed with the knob and by touch
    r.a().set_knob_mode(false);
    r.a().invoke_go(Page::Search);
    r.check("the keyboard comes up", |a| a.get_keyboard());
    r.run(500);
    r.input(Input::Knob(18));
    r.shot("keyboard-knob");
    press(&r);
    r.check("the knob types, with a capital first", |a| a.get_query() == "L");
    r.touch("o");
    // a finger that comes down beside a key and slides onto it
    let ((ex, ey), (wx, wy)) = (r.at("e"), r.at("w"));
    r.drag((ex, ey), (wx + 8.0, wy + 6.0));
    r.check("and so does a finger, also one that slides", |a| a.get_query() == "Low" && a.get_key_down() == -1);
    r.touch("space"); r.touch("space"); r.touch("back");
    r.check("space and delete", |a| a.get_query() == "Low");
    r.check("search", |a| a.get_result_count() > 4 && !a.get_searching());
    r.run(700);
    r.shot("search");
    r.input(Input::Back);
    r.check("back puts the keyboard away and stays", |a| !a.get_keyboard() && a.get_page() == Page::Search);
    r.shot("search-results");
    r.tap(300.0, 54.0);
    r.check("a tap in the field brings it back", |a| a.get_keyboard());
    r.run(400);
    r.touch("symbols"); r.touch("7");
    r.check("digits", |a| a.get_query() == "Low7");
    // the cursor: a press puts it between letters, a finger drags it, and typing and deleting happen there
    let field = |r: &Rig, at: usize| { let all = app::widths(); let _ = r; 16.0 + 54.0 + 60.0 + all[at] };
    let (cx, cy) = (field(&r, 1), 64.0);
    r.tap(cx, cy);
    r.check("a press puts the cursor after the first letter", |a| a.get_query_before() == "L");
    r.touch("ABC"); r.touch("a");
    r.check("typing goes in there", |a| a.get_query() == "Laow7");
    r.shot("search-cursor");
    r.touch("back");
    r.check("and so does deleting", |a| a.get_query() == "Low7" && a.get_query_before() == "L");
    r.finger(40, &[(cx, cy), (field(&r, 2), cy), (field(&r, 3), cy), (field(&r, 4) + 20.0, cy)]);
    r.check("a finger drags it to the end", |a| a.get_query_before() == "Low7");
    r.touch("back");
    r.check("where a letter is taken off", |a| a.get_query() == "Low");
    let (x, y) = r.at("back");
    let w = r.app.window();
    w.dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    r.run(900);
    w.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    r.check("holding delete clears the field", |a| a.get_query().is_empty());
    // gliding from letter to letter types a word, and offers others
    let glide = |r: &Rig, word: &str| {
        let shift = r.a().get_shift();
        let k: Vec<(f32, f32)> = word.chars().map(|c| r.at(&if shift { c.to_uppercase().to_string() } else { c.to_string() })).collect();
        let mut way = vec![k[0]];
        for p in k.windows(2) { for i in 1..=6 { let t = i as f32 / 6.0; way.push((p[0].0 + (p[1].0 - p[0].0) * t, p[0].1 + (p[1].1 - p[0].1) * t + 2.0)); } }
        r.finger(0, &way);
    };
    r.check("the words are there", |_| app::has_words());
    glide(&r, "summer");
    r.check("a swipe over the keys types a word", |a| a.get_query() == "Summer" && a.get_guesses().row_count() > 1);
    r.run(300);
    glide(&r, "night");
    r.check("and the next one, with a space", |a| a.get_query() == "Summer night");
    r.shot("search-glide");
    r.touch("back");
    r.check("delete takes the whole word off again", |a| a.get_query() == "Summer ");
    r.touch("n");
    r.check("and presses still type letters", |a| a.get_query() == "Summer n" && a.get_guesses().row_count() == 0);
    r.a().invoke_clear_query();
    r.run(200);
    r.touch("L"); r.touch("o"); r.touch("w");
    r.check("results again", |a| a.get_result_count() > 4 && !a.get_searching());
    r.run(500);
    r.finger(0, &[(300.0, 170.0), (301.0, 160.0), (302.0, 145.0), (302.0, 125.0)]);
    r.check("a scroll puts the keyboard away", |a| !a.get_keyboard() && a.get_page() == Page::Search);
    r.run(600);
    r.tap(300.0, 54.0);
    r.check("and a tap in the field brings it back", |a| a.get_keyboard());
    // the keyboard belongs to Search: whatever leaves it takes the keyboard along
    r.a().invoke_go(Page::Home);
    r.check("leaving Search takes the keyboard away", |a| !a.get_keyboard());
    r.a().invoke_go(Page::Search);
    r.run(300);
    app::ui(|s| s.idle(61)); r.run(1500);
    r.check("so does the player that opens by itself", |a| !a.get_keyboard() && a.get_player_open());
    r.input(Input::Back);
    r.check("and back is not stuck behind it", |a| !a.get_player_open() && !a.get_keyboard());

    // buttons
    r.input(Input::Preset(1, false));
    r.input(Input::Preset(1, true));
    r.run(800);
    r.input(Input::Preset(1, false));
    r.check("holding a preset keeps it", |a| a.get_toast().starts_with("Button 1 now plays"));
    r.shot("preset");

    // settings
    r.a().invoke_go(Page::Settings);
    r.shot("settings");
    r.input(Input::Knob(3));
    press(&r);
    r.check("a press takes hold of a value", |a| a.get_setting_sel() == row(a, "lyrics") && a.get_setting_edit());
    r.input(Input::Knob(2));
    r.check("turning changes it", |a| value(a, "lyrics") == "0.2 s earlier");
    r.shot("settings-knob");
    r.input(Input::Knob(-2));
    press(&r);
    r.input(Input::Knob(1));
    r.check("and a press lets go", |a| a.get_setting_sel() == row(a, "lyrics") + 1 && !a.get_setting_edit());
    for _ in 0..3 { r.a().invoke_pick_setting(row(&r.a(), "lyrics"), 1); }
    r.check("lyric timing for every song", |a| value(a, "lyrics") == "0.3 s earlier");
    r.check("what is for repairs is not in the list", |a| (0..a.get_settings().row_count()).all(|i| a.get_settings().row_data(i).unwrap().key != "ssh"));
    r.a().invoke_about_held();
    r.check("until About is held", |a| a.get_settings().row_data(row(a, "ssh") as usize).is_some());
    r.a().invoke_about_held();
    r.a().invoke_pick_setting(row(&r.a(), "town"), 0);
    r.run(400);
    r.touch("L");
    r.check("towns are found", |a| a.get_result_count() == 2);
    r.a().invoke_open_card("place:0".into());
    r.check("weather", |a| a.get_temp() == "31°" && slint::Model::row_count(&a.get_days()) == 5 && slint::Model::row_count(&a.get_hours()) == 8);
    r.a().invoke_go(Page::Weather);
    r.run(2600);
    r.shot("weather");

    // quick settings
    r.bt(BtEvent::Status(true, Some(80)));
    r.drag((300.0, 10.0), (300.0, 200.0));
    r.check("quick settings come down from the top", |a| a.get_quick());
    r.shot("quick-settings");
    r.tap(16.0 + (models::window().0 - 16.0 - models::KNOB / models::scale()) / 2.0, 80.0);
    r.check("brightness by touch", |a| (a.get_bright() - 50).abs() <= 1 && !a.get_auto_bright());
    r.input(Input::Knob(2)); r.input(Input::Knob(-2)); press(&r); r.input(Input::Knob(4)); press(&r);
    r.check("and by knob", |a| (a.get_bright() - 70).abs() <= 1);
    r.input(Input::Knob(2)); press(&r); r.input(Input::Knob(2)); press(&r);
    r.check("sleep timer by knob", |a| a.get_sleep_label() == "30 min");
    r.shot("quick-settings-knob");
    r.a().invoke_quick_do(2); r.a().invoke_quick_do(2); r.a().invoke_quick_do(2);
    r.check("a tap goes on to off", |a| a.get_sleep_label() == "Off");
    r.drag((300.0, 276.0), (300.0, 160.0));
    r.check("swiping up closes them", |a| !a.get_quick());
    r.a().invoke_go(Page::Home);
    r.input(Input::Top(true));
    r.input(Input::Top(false));
    r.check("top button shows the clock", |a| a.get_sheet() == Sheet::Saver);
    r.shot("clock");
    r.input(Input::Back);

    // a preset button that opens a page
    r.a().invoke_go(Page::Settings);
    r.a().invoke_pick_setting(row(&r.a(), "button2"), 4);
    r.check("a button can open a page", |a| value(a, "button2") == "Weather");
    r.a().set_setting_sel(row(&r.a(), "button2")); r.a().set_knob_mode(true);
    r.shot("settings-buttons");
    r.input(Input::Preset(2, true)); r.input(Input::Preset(2, false));
    r.check("and does", |a| a.get_page() == Page::Weather);
    r.a().set_knob_mode(false);

    // swipes: a shelf goes sideways and the page up and down, whatever the thumb does besides
    r.a().invoke_go(Page::Home);
    r.run(400);
    let below = models::BELOW / models::scale();
    let (x, y) = app::seen();
    r.drag((420.0, 150.0), (220.0, 100.0));
    r.check("a slanted swipe sideways moves the shelf and not the page", |_| { let n = app::seen(); n.0 > x && n.1 == y });
    for _ in 0..2 { r.drag((300.0, below + 90.0), (240.0, below - 120.0)); }
    r.check("a slanted swipe up moves the page", |_| app::seen().1 > y);
    // the knob goes on from what the finger left on screen
    }
    r.a().invoke_go(Page::Home);
    for _ in 0..2 { r.drag((300.0, 120.0), (300.0, 300.0)); }
    r.a().set_knob_mode(false); r.a().set_home_shelf(0); r.a().set_home_card(0);
    r.drag((420.0, 150.0), (120.0, 150.0));
    r.run(1200);
    let first = app::first_card(0) as i32;
    r.input(Input::Knob(1));
    r.check("the knob starts on the first card in view", |a| first > 0 && a.get_knob_mode() && a.get_home_shelf() == 0 && a.get_home_card() == first);
    r.input(Input::Knob(1));
    r.check("and goes on from there", |a| a.get_home_card() == first + 1);
    r.run(500);
    r.shot("knob-home");
    r.tap(400.0, 36.0 + 8.0 + 222.0 + 10.0);
    r.check("a press beside the cards takes the knob to that shelf", |a| a.get_home_shelf() == 1 && a.get_knob_mode() && a.get_page() == Page::Home);
    r.a().set_knob_mode(false);
    for _ in 0..2 { r.drag((300.0, 120.0), (300.0, 300.0)); }
    // thumbs: arcs, flicks, slow starts and touches that stop something. None of them may open what they are on.
    let (wide, high) = models::window();
    let (mx, my) = (wide * 0.6, high * 0.45);
    let home = |r: &mut Rig, what: &str, across: bool, rest: u64, way: Vec<(f32, f32)>| {
        r.run(500);
        r.a().invoke_go(Page::Home);
        let before = app::seen();
        r.finger(rest, &way.iter().map(|p| (mx + p.0, my + p.1)).collect::<Vec<_>>());
        r.run(700);
        let n = app::seen();
        r.check(&format!("{what}{}", if n == before { ", but nothing moved" } else { "" }), |a| a.get_page() == Page::Home && (if across { n.0 != before.0 && n.1 == before.1 } else { n.1 != before.1 && n.0 == before.0 }));
    };
    let arc = |x: f32, y: f32| (0..=30).map(|i| { let a = i as f32 / 30.0 * 1.5; (x * (1.0 - a.cos()), y * a.sin()) }).collect::<Vec<_>>();
    home(&mut r, "an arc that starts upward moves the shelf", true, 0, arc(-260.0, -60.0));
    home(&mut r, "an arc that starts downward moves it back", true, 0, arc(260.0, 60.0));
    home(&mut r, "a slow start on a card moves the shelf", true, 700, (0..=60).map(|i| (-4.0 * i as f32, 0.7 * i as f32)).collect());
    home(&mut r, "and back, slower than half a second for the first bit", true, 0, (0..=140).map(|i| (if i < 80 { 0.09 * i as f32 } else { 7.2 + 4.0 * (i - 80) as f32 }, 0.0)).collect());
    home(&mut r, "a short flick moves the shelf", true, 0, vec![(0.0, 0.0), (-12.0, 2.0), (-40.0, 6.0), (-75.0, 9.0), (-110.0, 11.0)]);
    let still = |r: &mut Rig, what: &str, rest: u64, way: Vec<(f32, f32)>| { r.finger(rest, &way.iter().map(|p| (mx + p.0, my + p.1)).collect::<Vec<_>>()); r.run(300); r.check(what, |a| a.get_page() == Page::Home); };
    still(&mut r, "a tiny flick opens nothing", 0, vec![(0.0, 0.0), (-6.0, 1.0), (-15.0, 2.0)]);
    r.run(1500);
    r.finger(0, &[(mx, my), (mx + 40.0, my), (mx + 90.0, my), (mx + 150.0, my)]);
    still(&mut r, "a touch that stops a gliding shelf opens nothing", 20, vec![(0.0, 0.0)]);
    r.finger(0, &[(mx, my), (mx - 40.0, my), (mx - 90.0, my), (mx - 150.0, my)]);
    still(&mut r, "nor when it rests there", 400, vec![(0.0, 0.0)]);
    home(&mut r, "a swipe up or down still moves the page", false, 0, vec![(0.0, 0.0), (3.0, -20.0), (8.0, -60.0), (14.0, -110.0), (20.0, -150.0)]);
    r.run(3200);
    r.tap(mx, my);
    r.check("and a press opens what is under it", |a| a.get_page() != Page::Home || a.get_player_open());
    r.a().set_player_open(false);
    r.a().invoke_go(Page::Home);

    // every size, with everything on its screen
    for (i, (name, k)) in models::SCALES.iter().enumerate() {
        r.a().invoke_go(Page::Settings);
        let at = row(&r.a(), "size");
        for _ in 0..4 { r.a().invoke_pick_setting(at, -1); }
        for _ in 0..i { r.a().invoke_pick_setting(at, 1); }
        r.check(&format!("size {name}"), |a| value(a, "size") == *name && models::scale() == *k);
        let name = name.replace(' ', "-").to_lowercase();
        r.shot(&format!("{name}-settings"));
        r.a().invoke_go(Page::Home); r.run(900); r.shot(&format!("{name}-home"));
        r.a().invoke_go(Page::Library); r.run(900); r.shot(&format!("{name}-library"));
        r.a().invoke_go(Page::Weather); r.shot(&format!("{name}-weather"));
        r.a().invoke_go(Page::Search); r.run(400); r.a().invoke_clear_query(); r.run(400);
        r.touch("L"); r.touch("o"); r.touch("w");
        r.check("typing at this size", |a| a.get_query() == "Low");
        r.run(900); r.shot(&format!("{name}-search"));
        r.a().invoke_clear_query();
        r.a().set_player_open(true); r.run(900);
        let on = r.a().get_playing();
        r.touch("play");
        r.check("and the player's buttons", move |a| a.get_playing() != on);
        r.touch("play");
        r.shot(&format!("{name}-player"));
        r.touch("lyrics"); r.run(600);
        r.check("and its lyrics", |a| a.get_lyrics_open());
        r.input(Input::Back); r.input(Input::Back);
        r.drag((300.0, 10.0), (300.0, 200.0)); r.shot(&format!("{name}-quick")); r.input(Input::Back);
    }
    r.a().invoke_go(Page::Settings);
    r.a().invoke_pick_setting(row(&r.a(), "size"), -1);

    {
        use serde_json::json;
        // pop-ups, over whatever is on
        r.a().set_player_open(true);
        phone(json!({"news": "note", "icon": 1, "key": "n1", "app": "Messages", "title": "Mara Okoye", "text": "Running ten minutes late, save me a seat by the window"}));
        r.check("a notification slides in", |a| a.get_note_shown() && a.get_note_title() == "Mara Okoye" && a.get_note_has_icon());
        r.shot("note");
        r.input(Input::Knob(1));
        r.check("the knob still belongs to the music", |a| a.get_volume_shown() && a.get_note_shown());
        r.input(Input::Back);
        r.check("back puts it away, and only it", |a| !a.get_note_shown() && a.get_player_open());
        phone(json!({"news": "note", "key": "n2", "app": "Mail", "title": "Two", "text": "x"}));
        r.check("the next one comes", |a| a.get_note_shown() && a.get_note_title() == "Two" && !a.get_note_has_icon());
        phone(json!({"news": "note.gone", "key": "n2"}));
        r.check("and goes when it is read on the phone", |a| !a.get_note_shown());
        // the page with all of them
        r.input(Input::Back); r.a().set_player_open(false);
        waiting(14);
        r.check("the bell says that something waits", |a| a.get_notice_count() == 14 && a.get_notices().row_count() == 0);
        r.a().invoke_go(Page::Notes);
        r.check("the page has every one, with its app's picture", |a| a.get_notices().row_count() == 14 && a.get_notices().iter().all(|n| n.has_icon));
        r.run(2500); // the volume goes first
        r.shot("notes");
        for _ in 0..3 { r.input(Input::Knob(1)); }
        r.check("the knob goes through them", |a| a.get_notice_sel() >= 2 && a.get_knob_mode());
        let at = r.a().get_notice_sel();
        press(&r);
        r.check("a press opens one", |a| a.get_notice_open() == at);
        r.input(Input::Knob(1));
        r.check("the knob goes on to the next", |a| a.get_notice_open() == at + 1);
        let title = r.a().get_notices().row_data(at as usize + 1).unwrap().title;
        waiting(at as usize + 2);
        r.check("it stays when others go", |a| a.get_notices().row_count() == at as usize + 2 && a.get_notice_open() == at + 1 && a.get_notices().row_data(at as usize + 1).unwrap().title == title);
        waiting(1);
        r.check("and the list is back when it goes itself", |a| a.get_notices().row_count() == 1 && a.get_notice_open() == -1);
        r.tap(200.0, 28.0 + 42.0 + 40.0);
        r.check("a tap opens one too", |a| a.get_notice_open() == 0);
        r.shot("notes-reading");
        r.input(Input::Back);
        r.check("back goes to the list", |a| a.get_notice_open() == -1 && a.get_page() == Page::Notes);
        waiting(0);
        r.check("nothing left", |a| a.get_notices().row_count() == 0 && a.get_notice_count() == 0 && a.get_notice_note() == "No unread notifications");
        phone(json!({"set": {"notes": null}})); phone(json!({"news": "notes", "count": 0}));
        r.check("without access it says what to press", |a| a.get_notice_note().contains("Fix"));
        r.a().invoke_go(Page::Home); r.a().set_player_open(true); r.run(600);
        // a song on another device. At first Spotify on the phone is asleep
        if !r.a().get_playing() { r.touch("play"); }
        phone(json!({"news": "playing", "title": ""}));
        r.run(4500);
        r.check("the phone is asked to wake Spotify", |_| phone(json!({"set": {}})).contains(r#""news":"silent""#));
        r.run(16_000);
        r.check("and the lyrics page says why there are none", |a| a.get_lyrics_note().starts_with("No lyrics, because Spotify"));
        on_the_phone(&mut r);
        let away = |title: &str, on: bool, at: u32| phone(json!({"news": "playing", "app": "Spotify", "title": title, "artist": "Ada Fenn", "album": "Field Days", "length": 214_000, "on": on, "away": true, "seek": true, "at": at, "cover": 0}));
        away("Paper Lanterns", true, 41_000);
        r.touch("lyrics");
        r.check("lyrics for a song on another device", |a| a.get_lyrics_open() && a.get_lyrics_synced() && a.get_line_count() == 14 && a.get_line() >= 5);
        let was = r.a().get_line();
        r.check("and they move on", |a| a.get_line() > was);
        r.input(Input::Back); r.run(600);
        r.touch("play");
        r.check("a pause here stops them", |a| !a.get_playing() && phone(json!({"set": {}})).contains(r#""do":"elsewhere""#));
        r.touch("lyrics"); r.run(900);
        let was = r.a().get_line(); r.run(9000);
        r.check("until it plays again", |a| a.get_line() == was);
        r.input(Input::Back); r.run(600); r.touch("play");
        r.check("and the player goes on", |a| a.get_playing());
        phone(json!({"news": "call", "key": "c1", "app": "Phone", "name": "Rook Wren", "running": false}));
        r.check("a call rings", |a| a.get_call() == "ringing");
        press(&r);
        r.check("a press meant for the music doesn't answer it", |a| a.get_call() == "ringing" && a.get_playing());
        r.shot("call");
        r.input(Input::Knob(-1));
        r.check("the knob goes to decline", |a| a.get_call_sel() == 0);
        press(&r);
        r.run(300);
        r.check("and a press declines", |a| a.get_call().is_empty() && phone(json!({"set": {}})).contains("call c1 decline"));
        phone(json!({"news": "call.gone", "key": "c1"}));
        phone(json!({"news": "call", "key": "c2", "app": "Phone", "name": "Rook Wren", "running": false}));
        r.check("the next call rings", |a| a.get_call() == "ringing");
        r.run(800);
        press(&r);
        r.run(300);
        r.check("a press answers", |_| phone(json!({"set": {}})).contains("call c2 answer"));
        phone(json!({"news": "call", "key": "c2", "app": "Phone", "name": "Rook Wren", "running": true}));
        r.check("while it runs it can be ended", |a| a.get_call() == "running" && a.get_on_call());
        r.shot("call-running");
        phone(json!({"news": "call.gone", "key": "c2"}));
        r.check("the end of it is seen", |a| a.get_call().is_empty() && !a.get_on_call());
        // without the phone, and back
        let before = r.a().get_title();
        phone(json!({"set": {"online": false}}));
        r.check("a phone without internet is said so", |a| a.get_app_on() && !a.get_online());
        r.shot("offline");
        phone(json!({"set": {"online": true}}));
        r.check("and it carries on when it is back", move |a| a.get_online() && a.get_linked() && a.get_title() == before);
    }

    // the limited, unlinked mode
    r.a().invoke_go(Page::Settings);
    r.a().set_knob_mode(false);
    r.a().invoke_pick_setting(0, 0);
    r.check("unlinking asks first", |a| a.get_linked() && slint::Model::row_data(&a.get_settings(), 0).unwrap().value == "Press again to confirm");
    r.a().invoke_pick_setting(0, 0);
    r.check("then unlinks", |a| !a.get_linked());
    // any player on the phone, told by the app
    let glass = |on: bool, at: u32| { phone(serde_json::json!({"set": {"title": "Glasshouse"}})); phone(serde_json::json!({"news": "playing", "app": "YouTube Music", "title": "Glasshouse", "artist": "Rook & Wren", "album": "Night Bus", "at": at, "length": 187000, "on": on, "seek": true, "liked": false, "shuffle": false, "repeat": "off"})); };
    glass(true, 60_000);
    r.check("another player shows by name", |a| a.get_device_name() == "YouTube Music" && a.get_seekable());
    r.a().set_player_open(true);
    r.run(400);
    r.touch("play");
    r.check("and can be paused", |a| !a.get_playing() && phone(serde_json::json!({"set": {}})).contains(r#""do":"pause""#));
    r.touch("bar");
    r.check("and moved along", |a| a.get_progress() > 0.45 && phone(serde_json::json!({"set": {}})).contains(r#""do":"seek""#));
    r.touch("shuffle"); r.touch("like");
    r.check("and shuffled and liked, with nothing linked", |a| a.get_shuffle() && a.get_liked() && { let l = phone(serde_json::json!({"set": {}})); l.contains(r#""do":"shuffle""#) && l.contains(r#""do":"like""#) });
    glass(true, 60_000);
    r.check("without a link the song still shows", |a| a.get_title() == "Glasshouse" && a.get_playing());
    r.check("and finds its cover", |a| a.get_has_cover());
    r.a().invoke_go(Page::Home);
    r.shot("unlinked-home");
    r.a().set_player_open(true);
    r.shot("unlinked-player");
    println!("{} pictures, {} failed, {} things that don't fit", r.n, r.failed, r.misfits);
    std::process::exit(if r.failed + r.misfits == 0 { 0 } else { 1 });
}

/// Every screen with the longest and the oddest it may have to show, at the sizes named in `which` (0 to 3).
fn gallery(r: &mut Rig, which: &str) {
    use crate::{Day, Device, Hour, Setting, SetupStep};
    use slint::{ModelRc, VecModel};
    fn list<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
    const LONG: &str = "The Wild, the Innocent and the Very Long Way Home (Live at the Lakeside Pavilion, 2019 Remaster)";
    const WHO: &str = "Paper Kites Club, Rook & Wren, The Tin Harbour, Velvet Static, Mara Okoye";
    r.run(1500);
    for n in which.chars().filter_map(|c| c.to_digit(10)) {
        let size = models::SCALES[n as usize].0.replace(' ', "-").to_lowercase();
        app::ui(move |s| s.try_size(n as usize));
        r.run(900);
        let fits = |a: &App| a.get_has_cover() && a.get_cover().size().width == models::px(models::cover());
        r.check("the song's cover comes in this size", fits);
        let (one, other) = (n as usize, (n as usize + 1) % 4);
        app::ui(move |s| { s.try_size(other); s.try_size_early(one); });
        r.run(100);
        r.check("also when the size changes while a cover loads", fits);
        knob(r, &size);
        let name = |s: &str| format!("{size}-{s}");
        let app = r.app.clone_strong();
        let set = |f: &dyn Fn(&App)| f(&App::get(&app));
        set(&|a| { a.set_temp("-12°".into()); a.set_sky("snow".into()); a.set_sky_text("Freezing rain".into()); a.set_place("Llanfairpwllgwyngyll, Wales".into()); a.set_high_low("High -9°, low -23°".into()); a.set_feels("-27°".into()); a.set_wind("38 mph".into()); a.set_humidity("100%".into());
            a.set_hours(list((0..8).map(|i| Hour { time: ["10 AM", "11 AM", "12 PM", "1 PM", "2 PM", "3 PM", "4 PM", "5 PM"][i].into(), icon: "rain".into(), temp: "-12°".into(), rain: "100%".into() }).collect()));
            a.set_days(list(["Wed", "Thu", "Mon", "Sun", "Sat"].iter().map(|d| Day { name: (*d).into(), icon: "snow".into(), high: "-10°".into(), low: "-23°".into(), rain: "100%".into() }).collect()));
            a.set_phone_battery(100); });
        // pages
        let (cx, h) = (models::window().0 * 0.4, models::window().1);
        let top = |r: &mut Rig| { for _ in 0..4 { r.drag((cx, h * 0.35), (cx, h * 0.8)); } r.run(500); };
        r.a().invoke_go(Page::Home); r.run(300); top(r); r.shot(&name("home"));
        r.drag((cx, h * 0.6), (cx, h * 0.6 - 60.0)); r.shot(&name("home-scrolled"));
        r.drag((cx * 1.6, h * 0.4), (cx * 1.6 - 90.0, h * 0.4)); r.shot(&name("home-shelf-scrolled"));
        r.a().set_home_shelf(1); r.a().set_home_card(1); r.a().set_knob_mode(true); app::ui(|s| s.refill()); r.run(700); r.shot(&name("home-knob")); r.a().set_knob_mode(false); top(r);
        set(&|a| { a.set_online(false); a.set_app_on(false); }); r.shot(&name("home-connecting"));
        set(&|a| { a.set_online(true); a.set_app_on(true); });
        r.a().invoke_go(Page::Weather); r.shot(&name("weather"));
        waiting(14); r.a().invoke_go(Page::Notes); r.run(900); top(r); r.shot(&name("notes"));
        r.a().set_notice_sel(0); r.a().set_knob_mode(true); r.input(Input::Knob(2)); r.shot(&name("notes-knob")); r.a().set_knob_mode(false); top(r);
        r.a().invoke_read_notice(0); r.shot(&name("notes-long")); r.a().invoke_read_notice(2); r.shot(&name("notes-short")); r.input(Input::Back);
        set(&|a| a.set_notices(list(vec![crate::Notice { app: LONG.into(), title: LONG.into(), text: LONG.repeat(5).into(), time: "yesterday".into(), icon: Default::default(), has_icon: false }]))); r.shot(&name("notes-odd")); r.a().invoke_read_notice(0); r.shot(&name("notes-odd-open")); r.input(Input::Back);
        waiting(0); r.run(500); r.shot(&name("notes-none"));
        r.a().invoke_go(Page::Library); r.run(900); r.shot(&name("library"));
        r.a().invoke_pick_tab(3); r.run(900); r.shot(&name("liked"));
        r.a().invoke_pick_tab(0); r.run(400);
        r.a().invoke_open_card("spotify:playlist:pl1".into()); r.run(1500);
        set(&|a| { let mut d = a.get_detail(); d.title = LONG.into(); d.sub = WHO.into(); a.set_detail(d); });
        top(r); r.shot(&name("playlist")); r.drag((cx, h * 0.7), (cx, h * 0.7 - 70.0)); r.shot(&name("playlist-scrolled")); r.drag((cx, h * 0.7), (cx, h * 0.2)); r.shot(&name("playlist-songs"));
        r.a().invoke_open_card("spotify:album:al2".into()); r.run(1500); top(r); r.shot(&name("album"));
        r.a().set_track_sel(-3); r.a().set_knob_mode(true); r.input(Input::Knob(1)); r.input(Input::Knob(1)); r.shot(&name("album-knob-like")); r.input(Input::Knob(1)); r.shot(&name("album-knob-first")); r.input(Input::Knob(3)); r.shot(&name("album-knob-fourth")); r.a().set_knob_mode(false);
        r.a().invoke_open_card("spotify:artist:ar1".into()); r.run(1500); top(r); r.shot(&name("artist"));
        r.a().invoke_open_radio(); r.run(2500); set(&|a| { let mut d = a.get_detail(); d.title = LONG.into(); a.set_detail(d); }); top(r); r.shot(&name("songs-like"));
        r.a().set_track_sel(-3); r.a().set_knob_mode(true); r.input(Input::Knob(1)); r.shot(&name("songs-like-knob")); r.a().set_knob_mode(false);
        r.a().invoke_go(Page::Settings); r.run(300); for _ in 0..3 { top(r); }
        for i in 0..7 { r.shot(&name(&format!("settings-{i}"))); r.drag((300.0, models::window().1 - 90.0), (300.0, models::window().1 - 90.0 - 120.0)); r.run(300); }
        set(&|a| a.set_settings(list(vec![
            Setting { key: "u".into(), title: "Update".into(), note: "Version 10.12.14 is on your phone".into(), value: "Install".into(), kind: "action".into(), on: false },
            Setting { key: "p".into(), title: "Phone".into(), note: "Samsung Galaxy S24 Ultra of the house, its app isn't connected".into(), value: "Press again to confirm".into(), kind: "action".into(), on: false },
            Setting { key: "s".into(), title: "Login over USB".into(), note: "Off until you turn it on, and again after a restart".into(), value: "".into(), kind: "switch".into(), on: true },
            Setting { key: "b".into(), title: "Button 1".into(), note: "Hold it to keep what's playing".into(), value: LONG.into(), kind: "step".into(), on: false }])));
        r.drag((300.0, 100.0), (300.0, 300.0)); r.shot(&name("settings-long"));
        r.a().invoke_go(Page::Search); r.a().invoke_clear_query(); r.run(400); r.shot(&name("search-empty"));
        set(&|a| { a.set_guesses(list(["Wonderfully", "Wonderful", "Wondering", "Watershed"].iter().map(|s| (*s).into()).collect())); }); r.shot(&name("search-guesses"));
        set(&|a| a.set_guesses(list(vec![])));
        r.touch("L"); r.touch("o"); r.touch("w"); r.run(1200); r.input(Input::Back); r.shot(&name("search-results"));
        r.a().invoke_clear_query(); r.run(300); r.input(Input::Back);
        // the player
        r.a().set_player_open(true); r.run(600);
        let songs: [(&str, &str, &str, &str, bool); 7] = [
            ("short", "Low", "Ada", "Low", true), ("two-lines", "The Long Way Home (With the Windows Down)", "Velvet Static", "Kindling", true),
            ("long", LONG, WHO, LONG, true), ("no-cover", LONG, WHO, "", false),
            ("japanese", "夜に駆ける、そして朝が来るまで歩き続ける長い長い道のり", "ずっと真夜中でいいのに。", "ぐされ", true),
            ("arabic", "أغنية طويلة جدا عن الطريق إلى البيت", "فيروز", "بيروت", true), ("one-word", "Supercalifragilisticexpialidocious", "Supercalifragilisticexpialidocious", "Supercalifragilisticexpialidocious", true)];
        for (what, title, artist, album, art) in songs {
            set(&|a| { a.set_title(title.into()); a.set_artist(artist.into()); a.set_album(album.into()); a.set_has_cover(art); a.set_elapsed("1:02:45".into()); a.set_remaining("-1:12:30".into()); a.set_device_name(if art { "Kitchen speaker" } else { "The big speaker in the living room upstairs" }.into()); });
            r.shot(&name(&format!("player-{what}")));
        }
        for (what, sel) in [("from", "from"), ("artist", "artist"), ("radio", "radio")] { set(&|a| { a.set_artist(if sel == "from" { "Ada" } else { WHO }.into()); a.set_source(if sel == "from" { "From Low" } else { LONG }.into()); a.set_source_open(true); a.set_player_sel(sel.into()); }); r.shot(&name(&format!("player-knob-{what}"))); }
        set(&|a| { a.set_player_sel("".into()); a.set_people(list(WHO.split(", ").chain([LONG]).map(Into::into).collect())); a.set_people_sel(0); a.set_sheet(Sheet::People); }); r.shot(&name("artists-sheet"));
        r.input(Input::Back); r.run(300);
        // over the player and the pages
        for (what, page) in [("over-player", true), ("over-home", false)] {
            r.a().set_player_open(page); if !page { r.a().invoke_go(Page::Home); } r.run(500);
            set(&|a| { a.set_note_title(WHO.into()); a.set_note_text(LONG.into()); a.set_note_app("Messages".into()); a.set_note_has_icon(false); a.set_note_shown(true); }); r.shot(&name(&format!("note-{what}")));
            set(&|a| { a.set_volume(60); a.set_volume_shown(true); }); r.shot(&name(&format!("note-volume-{what}"))); set(&|a| a.set_volume_shown(false));
            set(&|a| { a.set_note_shown(false); a.set_call_name(WHO.into()); a.set_call_app("WhatsApp".into()); a.set_call("ringing".into()); }); r.shot(&name(&format!("call-{what}")));
            set(&|a| a.set_call("running".into())); r.shot(&name(&format!("on-call-{what}")));
            set(&|a| { a.set_call("".into()); a.set_volume(100); a.set_volume_shown(true); }); r.shot(&name(&format!("volume-{what}")));
            set(&|a| { a.set_volume_shown(false); a.set_toast("Button 1 now plays The Very Long Way Home and Everything After It".into()); a.set_toast_shown(true); }); r.shot(&name(&format!("toast-{what}")));
            set(&|a| a.set_toast_shown(false)); r.run(300);
        }
        r.a().set_player_open(true); r.run(300);
        set(&|a| { a.set_lyrics_open(true); a.set_line_count(4); a.set_lyrics_synced(true); a.set_line(1); a.set_lines(list(["One short line", "And then a much longer line that has to go over three rows of the screen before it ends", "", "夜に駆ける"].iter().map(|s| (*s).into()).collect())); }); r.run(500); r.shot(&name("lyrics"));
        set(&|a| { a.set_line_count(0); a.set_lines(list(vec![])); a.set_lyrics_note("No lyrics, because Spotify on your phone doesn't name this song. Try opening it there.".into()); }); r.shot(&name("lyrics-none"));
        r.a().set_lyrics_open(false); r.run(400);
        r.a().invoke_open_sheet(Sheet::Queue); r.run(1200); r.shot(&name("queue"));
        set(&|a| a.set_queue_count(0)); r.shot(&name("queue-empty")); r.input(Input::Back); r.run(300);
        r.a().invoke_open_sheet(Sheet::Devices); r.run(1500); r.shot(&name("devices"));
        set(&|a| a.set_devices(list(vec![Device { id: "a".into(), name: "The big speaker in the living room upstairs".into(), kind: "Speaker".into(), active: true }]))); r.shot(&name("devices-long"));
        set(&|a| a.set_devices(list(vec![]))); r.shot(&name("devices-none")); r.input(Input::Back); r.run(300);
        r.a().set_player_open(false); r.a().invoke_go(Page::Home); r.run(400);
        set(&|a| { a.set_sleep_label("120 min".into()); a.set_clock("12:58".into()); a.set_date("Wednesday, September 30".into()); });
        r.drag((300.0, 10.0), (300.0, 200.0)); r.shot(&name("quick"));
        set(&|a| { a.set_on_call(true); a.set_call_name(WHO.into()); a.set_auto_bright(true); }); r.shot(&name("quick-call"));
        set(&|a| a.set_on_call(false)); r.input(Input::Back); r.run(300);
        r.input(Input::Top(true)); r.input(Input::Top(false)); r.run(400);
        set(&|a| { a.set_clock("12:58".into()); a.set_date("Wednesday, September 30".into()); }); r.shot(&name("clock"));
        set(&|a| a.set_has_track(false)); r.shot(&name("clock-only")); set(&|a| a.set_has_track(true)); r.input(Input::Back); r.run(300);
        for (what, note) in [("get", "Getting it from your phone. Music goes on. Press Back to stop."), ("put", "Putting it in place. Keep the Car Thing on power until it has restarted by itself.")] {
            set(&|a| { a.set_update("running".into()); a.set_update_note(note.into()); a.set_update_part(0.4); }); r.shot(&name(&format!("update-{what}")));
        }
        set(&|a| { a.set_update("".into()); a.set_temp("".into()); a.set_weather_note("The weather service isn't answering. Trying again in a moment.".into()); }); r.a().invoke_go(Page::Weather); r.shot(&name("weather-none"));
        // the first start
        set(&|a| { a.set_page(Page::Setup); a.set_setup_name("ThingRevived".into()); a.set_setup_note("Waiting for your phone. Open the ThingRevived app there.".into()); a.set_pin_device("Samsung Galaxy S24 Ultra of the house".into()); a.set_pin("482 913".into()); });
        for (what, step) in [("pair", SetupStep::Bluetooth), ("code", SetupStep::Confirm), ("app", SetupStep::Connecting), ("link", SetupStep::Link)] { set(&|a| a.set_step(step)); r.shot(&name(&format!("setup-{what}"))); }
        set(&|a| { a.set_page(Page::Home); a.set_perf_on(false); });
    }
    println!("{} pictures, {} things that don't fit", r.n, r.misfits);
    std::process::exit(if r.misfits == 0 { 0 } else { 1 });
}

/// Whatever the knob is on has to be all in view a moment later: after steps in both directions, fast ones, a list
/// that a finger moved or that still glides, a press, and a list that was filled anew.
fn knob(r: &mut Rig, size: &str) {
    let mut seed = 7u32;
    let mut dice = move |n: u32| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); (seed >> 16) % n };
    let (w, h) = models::window();
    let mut bad = 0;
    for (name, page) in [("home", Page::Home), ("library", Page::Library), ("liked", Page::Library), ("playlist", Page::Detail), ("album", Page::Detail), ("artist", Page::Detail), ("like", Page::Detail), ("people", Page::Home), ("search", Page::Search), ("settings", Page::Settings), ("notes", Page::Notes), ("queue", Page::Home)] {
        if std::env::var("ONLY").is_ok_and(|o| !o.split(',').any(|x| x == name)) { continue; }
        r.a().set_knob_mode(false);
        match name {
            "library" => { r.a().invoke_go(Page::Library); r.a().invoke_pick_tab(0); }
            "liked" => { r.a().invoke_go(Page::Library); r.a().invoke_pick_tab(3); }
            "playlist" => r.a().invoke_open_card("spotify:playlist:pl1".into()),
            "album" => r.a().invoke_open_card("spotify:album:al2".into()),
            "artist" => r.a().invoke_open_card("spotify:artist:ar1".into()),
            "like" => { r.a().invoke_open_radio(); r.run(1500); }
            "people" => { let a = r.a(); a.set_player_open(true); a.set_people(slint::ModelRc::new(slint::VecModel::from((1..=9).map(|i| format!("Artist {i}").into()).collect::<Vec<_>>()))); a.set_people_sel(0); a.set_sheet(Sheet::People); }
            "search" => { r.a().invoke_go(Page::Search); r.a().invoke_clear_query(); r.run(400); r.touch("L"); r.touch("o"); r.touch("w"); r.run(1200); r.input(Input::Back); }
            "notes" => { waiting(23); r.a().invoke_go(Page::Notes); }
            "queue" => { r.a().invoke_go(Page::Home); r.a().set_player_open(true); r.a().invoke_open_sheet(Sheet::Queue); }
            _ => r.a().invoke_go(page),
        }
        r.run(1300);
        let mut done = vec![];
        for _ in 0..16 {
            let what = match dice(9) {
                0 | 1 => { let n = dice(3) as i32 - 1; r.input(Input::Knob(if n == 0 { 1 } else { n })); "a step" }
                2 => { r.input(Input::Knob(1 + dice(9) as i32)); "a fast turn on" }
                3 => { r.input(Input::Knob(-1 - dice(9) as i32)); "a fast turn back" }
                4 => { for _ in 0..12 { r.input(Input::Knob(1)); } "a long turn" }
                5 => { let up = dice(2) == 0; let (a, b) = (h * 0.62, h * 0.3); r.drag((w * 0.4, if up { a } else { b }), (w * 0.4, if up { b } else { a })); r.input(Input::Knob(1)); r.input(Input::Knob(1)); "after a finger moved it" }
                6 => { let a = h * 0.62; r.finger(0, &[(w * 0.4, a), (w * 0.4, a - 30.0), (w * 0.4, a - 70.0), (w * 0.4, a - 110.0)]); r.run(60); r.input(Input::Knob(1)); r.run(30); r.input(Input::Knob(1)); "while it glides" }
                7 if name == "home" => { r.finger(0, &[(w * 0.6, h * 0.4), (w * 0.5, h * 0.4), (w * 0.3, h * 0.4), (w * 0.15, h * 0.4)]); r.run(50); r.input(Input::Knob(1)); r.input(Input::Knob(1)); "while a shelf glides" }
                7 => { r.input(Input::Knob(2)); r.input(Input::Knob(-1)); "on and back" }
                _ => { if name == "home" { app::ui(|s| s.refill()); } else { r.input(Input::Knob(1)); } "filled anew" }
            };
            done.push(what);
            r.run(360);
            if !r.a().get_knob_mode() { continue; }
            let ring = crate::fit::ring(r.app.window(), models::scale());
            if ring != Some(true) {
                bad += 1;
                println!("KNOB    {size} {name}, {what}: {}", if ring.is_none() { "nothing is marked" } else { "not all in view" });
                r.shot(&format!("{size}-knob-{name}-{bad}"));
                if bad > 12 { break; }
            }
        }
        r.input(Input::Back); if name == "queue" || name == "people" { r.a().set_player_open(false); }
    }
    r.misfits += bad;
    if bad == 0 { println!("ok      {size}: what the knob is on is always in view"); }
    r.a().set_knob_mode(false); r.a().invoke_go(Page::Library); r.a().invoke_pick_tab(0); r.a().invoke_go(Page::Home); r.run(400);
}
