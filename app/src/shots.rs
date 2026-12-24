//! Test build only: runs the real app against stand-in services with no display and saves what it
//! draws. `THINGREVIVED_SHOTS` is the output folder. Uses the software renderer, so pictures show
//! layout and state, never speed.
use crate::bt::{avrcp, BtEvent};
use crate::input::Input;
use crate::{app, App, MainWindow, Page, Sheet};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Global, LogicalPosition, Rgb8Pixel};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

type Event = Box<dyn FnOnce() + Send>;
struct Headless { window: Rc<MinimalSoftwareWindow>, start: Instant, tx: Sender<Event> }
struct Proxy(std::sync::Mutex<Sender<Event>>);
impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
    fn invoke_from_event_loop(&self, e: Event) -> Result<(), slint::EventLoopError> { self.0.lock().unwrap().send(e).map_err(|_| slint::EventLoopError::EventLoopTerminated) }
}
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Proxy(std::sync::Mutex::new(self.tx.clone())))) }
}

struct Rig { window: Rc<MinimalSoftwareWindow>, rx: Receiver<Event>, out: std::path::PathBuf, app: MainWindow, n: u32, failed: u32 }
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
        let f = std::fs::File::create(self.out.join(format!("{:02}-{name}.png", self.n))).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), 800, 480);
        e.set_color(png::ColorType::Rgb);
        let raw: Vec<u8> = b.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        e.write_header().unwrap().write_image_data(&raw).unwrap();
    }
    fn tap(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let w = self.app.window();
        w.dispatch_event(WindowEvent::PointerMoved { position });
        w.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        self.run(40);
        w.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        self.run(60);
    }
    fn input(&self, i: Input) { app::ui(move |s| s.input(i)); self.run(80); }
    fn bt(&self, e: BtEvent) { app::ui(move |s| s.sim(e)); self.run(40); }
}

fn agree(url: &str) -> bool {
    // the phone: follow the QR page to the stand-in for Spotify, and back
    let mut url = url.to_string();
    for _ in 0..4 {
        let a: ureq::Agent = ureq::Agent::config_builder().max_redirects(0).max_redirects_will_error(false).http_status_as_error(false).build().into();
        let Ok(mut r) = a.get(&url).call() else { return false };
        if let Some(l) = r.headers().get("location").and_then(|l| l.to_str().ok()) { url = l.into(); continue; }
        let linked = r.body_mut().read_to_string().is_ok_and(|b| b.contains("You're linked"));
        // the page's script does this in a real phone
        let zone = format!("{}/tz?z=America%2FNew_York", url.split("/cb").next().unwrap());
        return linked && a.get(&zone).call().is_ok_and(|r| r.status() == 204);
    }
    false
}

pub fn run() {
    let (tx, rx) = channel();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(slint::PhysicalSize::new(800, 480));
    slint::platform::set_platform(Box::new(Headless { window: window.clone(), start: Instant::now(), tx })).unwrap();
    let w = MainWindow::new().unwrap();
    w.show().unwrap();
    app::start(&w, false);
    let out = std::path::PathBuf::from(std::env::var("THINGREVIVED_SHOTS").unwrap_or_else(|_| "shots".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Rig { window, rx, out, app: w, n: 0, failed: 0 };

    // first start
    r.bt(BtEvent::Phone(None));
    r.shot("pair");
    r.bt(BtEvent::Confirm("My phone".into(), "482 913".into()));
    r.shot("pair-code");
    r.bt(BtEvent::PairingOver);
    r.bt(BtEvent::Phone(Some("My phone".into())));
    r.bt(BtEvent::TetherNote("Turn on Bluetooth tethering on your phone".into()));
    r.shot("connecting");
    r.bt(BtEvent::Tether(true));
    r.check("link screen comes right after pairing", |a| a.get_step() == crate::SetupStep::Link && a.get_page() == Page::Setup);
    r.shot("link-spotify");
    let url = format!("http://{}/", r.a().get_setup_url());
    let phone = std::thread::spawn(move || agree(&url));
    r.check("scanning the code links the account", |a| a.get_linked() && a.get_page() == Page::Home);
    r.run(300);
    if !phone.join().unwrap_or(false) { println!("FAILED  the phone page says it is linked"); r.failed += 1; } else { println!("ok      the phone page says it is linked"); }

    // home, weather
    let song = avrcp::Song { title: "Paper Lanterns".into(), artist: "Ada Fenn".into(), album: "Field Days".into(), duration_ms: 214_000, art_handle: String::new() };
    r.bt(BtEvent::MediaLink(true));
    r.bt(BtEvent::Media(avrcp::Event::Song(song)));
    r.bt(BtEvent::Media(avrcp::Event::Position(41_000, 214_000, true)));
    r.check("home has five shelves", |a| slint::Model::row_count(&a.get_shelves()) == 5);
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
    r.tap(562.0, 300.0);
    r.check("pause answers at once", |a| !a.get_playing());
    r.run(1800);
    r.check("Spotify agrees it is paused", |a| !a.get_playing());
    r.tap(562.0, 300.0);
    r.check("play answers at once", |a| a.get_playing());
    r.tap(408.0, 300.0);
    r.check("shuffle", |a| a.get_shuffle());
    r.tap(750.0, 300.0);
    r.check("repeat all", |a| a.get_repeat() == "context");
    r.tap(750.0, 300.0);
    r.check("repeat one", |a| a.get_repeat() == "track");
    let liked = r.a().get_liked();
    r.tap(56.0, 422.0);
    r.check("like", move |a| a.get_liked() != liked);
    r.run(1600);
    r.check("choices survive the next update", |a| a.get_shuffle() && a.get_repeat() == "track");
    r.shot("player-modes");
    r.input(Input::Knob(2));
    r.check("the knob changes volume", |a| a.get_volume_shown() && a.get_volume() == 48);
    r.shot("volume");
    r.tap(576.0, 208.0);
    r.check("seek", |a| a.get_progress() > 0.45 && a.get_progress() < 0.56);

    // lyrics
    r.tap(128.0, 422.0);
    r.check("lyrics are synced", |a| a.get_lyrics_open() && a.get_lyrics_synced() && a.get_line_count() == 14);
    r.bt(BtEvent::Media(avrcp::Event::Position(44_000, 214_000, true)));
    r.check("the right line is lit", |a| a.get_line() == 5 || a.get_line() == 6);
    r.shot("lyrics");
    r.a().set_sync_mode(true);
    for _ in 0..4 { r.input(Input::Knob(1)); }
    r.check("the knob nudges lyrics", |a| a.get_sync_label() == "0.4 s earlier");
    r.shot("lyrics-sync");
    r.input(Input::Press);
    r.check("a press keeps the timing", |a| !a.get_sync_mode() && a.get_sync_label() == "0.4 s earlier");
    r.input(Input::Back);
    r.check("back closes lyrics", |a| !a.get_lyrics_open() && a.get_player_open());

    // queue and devices
    r.run(400);
    r.tap(200.0, 422.0);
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
    r.a().invoke_open_card("spotify:artist:ar1".into());
    r.check("an artist opens", |a| a.get_detail_kind() == "Artist" && a.get_track_count() == 6);
    r.shot("artist");

    // search
    r.a().invoke_go(Page::Search);
    for k in ["l", "o", "w"] { r.a().invoke_key(k.into()); r.run(40); }
    r.check("search", |a| a.get_result_count() > 4 && !a.get_searching());
    r.run(700);
    r.shot("search");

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
    for _ in 0..3 { r.a().invoke_pick_setting(2, 1); }
    r.check("lyric timing for every song", |a| slint::Model::row_data(&a.get_settings(), 2).unwrap().value == "0.3 s earlier");
    r.a().invoke_pick_setting(3, 0);
    r.a().invoke_key("l".into());
    r.check("towns are found", |a| a.get_result_count() == 2);
    r.a().invoke_open_card("place:0".into());
    r.check("weather", |a| a.get_temp() == "31°" && slint::Model::row_count(&a.get_days()) == 3);
    r.a().invoke_go(Page::Home);
    r.input(Input::Top(true));
    r.input(Input::Top(false));
    r.check("top button shows the clock", |a| a.get_sheet() == Sheet::Saver);
    r.shot("clock");
    r.input(Input::Back);

    // the limited, unlinked mode
    r.a().invoke_go(Page::Settings);
    r.a().invoke_pick_setting(0, 0);
    r.check("unlinking asks first", |a| a.get_linked() && slint::Model::row_data(&a.get_settings(), 0).unwrap().value == "Press again to confirm");
    r.a().invoke_pick_setting(0, 0);
    r.check("then unlinks", |a| !a.get_linked());
    r.bt(BtEvent::Media(avrcp::Event::Song(avrcp::Song { title: "Glasshouse".into(), artist: "Rook & Wren".into(), album: "Night Bus".into(), duration_ms: 187_000, art_handle: String::new() })));
    r.bt(BtEvent::Media(avrcp::Event::Position(60_000, 187_000, true)));
    r.check("Bluetooth alone still shows the song", |a| a.get_title() == "Glasshouse" && a.get_playing());
    r.check("and finds its cover", |a| a.get_has_cover());
    r.a().invoke_go(Page::Home);
    r.shot("bluetooth-only-home");
    r.a().set_player_open(true);
    r.shot("bluetooth-only-player");
    println!("{} pictures, {} failed", r.n, r.failed);
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}
