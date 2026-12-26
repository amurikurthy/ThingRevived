//! Test build only: runs the real app against stand-in services with no display and saves what it
//! draws. `THINGREVIVED_SHOTS` is the output folder. Uses the software renderer, so pictures show
//! layout and state, never speed.
use crate::bt::{avrcp, BtEvent};
use crate::input::Input;
use crate::{app, App, MainWindow, Page, Sheet};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Global, LogicalPosition, Model, Rgb8Pixel};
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
    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        let at = |k: f32| LogicalPosition::new(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        let w = self.app.window();
        w.dispatch_event(WindowEvent::PointerMoved { position: at(0.0) });
        w.dispatch_event(WindowEvent::PointerPressed { position: at(0.0), button: PointerEventButton::Left });
        for i in 1..=8 { w.dispatch_event(WindowEvent::PointerMoved { position: at(i as f32 / 8.0) }); self.run(16); }
        w.dispatch_event(WindowEvent::PointerReleased { position: at(1.0), button: PointerEventButton::Left });
        self.run(400);
    }
    fn input(&self, i: Input) { app::ui(move |s| s.input(i)); self.run(80); }
    fn bt(&self, e: BtEvent) { app::ui(move |s| s.sim(e)); self.run(40); }
}

/// Has the phone do or say something.
fn phone(v: serde_json::Value) -> String {
    let a: ureq::Agent = ureq::Agent::config_builder().build().into();
    let at = std::env::var("THINGREVIVED_PHONE_CONTROL").unwrap();
    a.post(&at).send(v.to_string().as_str()).ok().and_then(|mut r| r.body_mut().read_to_string().ok()).unwrap_or_default()
}

fn press(r: &Rig) { r.input(Input::Press(true)); r.input(Input::Press(false)); }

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
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: crate::SCALE });
    window.set_size(slint::PhysicalSize::new(800, 480));
    slint::platform::set_platform(Box::new(Headless { window: window.clone(), start: Instant::now(), tx })).unwrap();
    let w = MainWindow::new().unwrap();
    w.show().unwrap();
    app::start(&w, false);
    let out = std::path::PathBuf::from(std::env::var("THINGREVIVED_SHOTS").unwrap_or_else(|_| "shots".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Rig { window, rx, out, app: w, n: 0, failed: 0 };

    // first start, over a link as thin and unreliable as Bluetooth can be
    let link = |rate: u32, loss: f32| { let _ = crate::net::get_bytes_within(&format!("{}/slow?rate={rate}&loss={loss}", std::env::var("THINGREVIVED_API").unwrap().trim_end_matches("/api")), 100, 20); };
    link(120_000, 0.3);
    r.bt(BtEvent::Phone(None));
    r.shot("pair");
    r.bt(BtEvent::Confirm("My phone".into(), "482 913".into()));
    r.shot("pair-code");
    r.bt(BtEvent::PairingOver);
    r.bt(BtEvent::Phone(Some("My phone".into())));
    // with THINGREVIVED_PHONE the whole test runs through the phone app's own code, and never has a tether
    let app = std::env::var("THINGREVIVED_PHONE").ok();
    if let Some(at) = &app {
        r.check("after pairing it asks for the phone app", |a| a.get_step() == crate::SetupStep::Connecting && a.get_setup_note().contains("Open the ThingRevived app"));
        r.shot("open-app");
        let (tx, rx) = channel();
        std::thread::spawn(move || for e in rx { app::ui(move |s| s.sim(e)); });
        crate::bt::app_over_tcp(at.clone(), tx);
        r.check("the app connects, and linking happens on the phone", |a| a.get_step() == crate::SetupStep::Link && a.get_setup_url().is_empty() && a.get_app_on());
        r.shot("link-on-phone");
        r.check("agreeing on the phone finishes the setup", |a| a.get_linked() && a.get_page() == Page::Home);
        r.check("the phone's battery and time zone arrive", |a| a.get_phone_battery() == 80 && !a.get_clock().is_empty());
    } else {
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
    }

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
    r.tap(418.0, 246.0);
    r.check("pause answers at once", |a| !a.get_playing());
    r.run(1800);
    r.check("Spotify agrees it is paused", |a| !a.get_playing());
    r.tap(418.0, 246.0);
    r.check("play answers at once", |a| a.get_playing());
    r.tap(292.0, 246.0);
    r.check("shuffle", |a| a.get_shuffle());
    r.tap(544.0, 246.0);
    r.check("repeat all", |a| a.get_repeat() == "context");
    r.tap(544.0, 246.0);
    r.check("repeat one", |a| a.get_repeat() == "track");
    let liked = r.a().get_liked();
    r.tap(36.0, 334.0);
    r.check("like", move |a| a.get_liked() != liked);
    r.run(1600);
    r.check("choices survive the next update", |a| a.get_shuffle() && a.get_repeat() == "track");
    r.shot("player-modes");
    r.input(Input::Knob(2));
    r.check("the knob changes volume", |a| a.get_volume_shown() && a.get_volume() == 48);
    r.shot("volume");
    r.tap(423.0, 178.0);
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
    r.tap(96.0, 334.0);
    r.check("lyrics are synced", |a| a.get_lyrics_open() && a.get_lyrics_synced() && a.get_line_count() == 14);
    r.bt(BtEvent::Media(avrcp::Event::Position(44_000, 214_000, true)));
    r.check("the right line is lit", |a| a.get_line() == 5 || a.get_line() == 6);
    r.shot("lyrics");
    r.a().set_sync_mode(true);
    for _ in 0..4 { r.input(Input::Knob(1)); }
    r.check("the knob nudges lyrics", |a| a.get_sync_label() == "0.4 s earlier");
    r.shot("lyrics-sync");
    press(&r);
    r.check("a press keeps the timing", |a| !a.get_sync_mode() && a.get_sync_label() == "0.4 s earlier");

    // other songs, with a lyrics service that is slow, then broken, then back
    let words = |wait: f32, fail: u32| { let _ = crate::net::get_bytes_within(&format!("{}/words?wait={wait}&fail={fail}", std::env::var("THINGREVIVED_API").unwrap().trim_end_matches("/api")), 100, 20); };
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
    r.tap(156.0, 334.0);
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
    // a scroll must only fill the row that comes in, or every cover is copied again
    r.a().set_test_scroll(true);
    r.run(4600);
    r.shot("library-end");
    r.a().set_test_scroll(false);
    r.run(200);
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
    r.check("an artist opens", |a| a.get_detail_kind() == "Artist" && a.get_track_count() == 6);
    r.shot("artist");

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
    r.check("the knob types", |a| a.get_query() == "l");
    r.tap(6.0 + 8.5 * 56.4, 202.0 + 25.0);
    r.tap(6.0 + 1.5 * 56.4, 202.0 + 25.0);
    r.check("and so does a finger", |a| a.get_query() == "low");
    r.check("search", |a| a.get_result_count() > 4 && !a.get_searching());
    r.run(700);
    r.shot("search");
    r.input(Input::Back);
    r.check("back puts the keyboard away and stays", |a| !a.get_keyboard() && a.get_page() == Page::Search);
    r.shot("search-results");
    r.tap(300.0, 54.0);
    r.check("a tap in the field brings it back", |a| a.get_keyboard());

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
    r.input(Input::Knob(4));
    press(&r);
    r.check("a press takes hold of a value", |a| a.get_setting_sel() == 4 && a.get_setting_edit());
    r.input(Input::Knob(2));
    r.check("turning changes it", |a| a.get_setting_sel() == 4 && a.get_settings().row_data(4).unwrap().value == "0.2 s earlier");
    r.shot("settings-knob");
    r.input(Input::Knob(-2));
    press(&r);
    r.input(Input::Knob(1));
    r.check("and a press lets go", |a| a.get_setting_sel() == 5 && !a.get_setting_edit());
    for _ in 0..3 { r.a().invoke_pick_setting(4, 1); }
    r.check("lyric timing for every song", |a| slint::Model::row_data(&a.get_settings(), 4).unwrap().value == "0.3 s earlier");
    r.a().invoke_pick_setting(5, 0);
    r.a().invoke_key("l".into());
    r.check("towns are found", |a| a.get_result_count() == 2);
    r.a().invoke_open_card("place:0".into());
    r.check("weather", |a| a.get_temp() == "31°" && slint::Model::row_count(&a.get_days()) == 5 && slint::Model::row_count(&a.get_hours()) == 8);

    // weather and radar
    r.a().invoke_go(Page::Weather);
    r.shot("weather");
    r.input(Input::Knob(1));
    r.shot("weather-hours");
    r.input(Input::Knob(1));
    r.shot("weather-days");
    r.input(Input::Knob(1));
    r.check("the radar opens, newest picture first", |a| a.get_weather_tab() == 1 && a.get_has_map() && a.get_has_radar() && a.get_radar_count() == 13);
    r.run(1500);
    r.input(Input::Knob(-20));
    r.check("the knob goes back in time and stops it", |a| a.get_radar_index() == 0 && !a.get_radar_playing());
    r.input(Input::Knob(12));
    r.shot("radar");
    r.tap(60.0 + 510.0 - 30.0, 26.0 + 28.0);
    r.check("it zooms in", |a| a.get_has_map() && a.get_has_radar() && a.get_radar_count() == 13);
    r.input(Input::Knob(-1));
    press(&r);
    r.check("a press plays it", |a| a.get_radar_playing());
    r.run(1200);
    r.input(Input::Back);
    r.check("back returns to the forecast", |a| a.get_page() == Page::Weather && a.get_weather_tab() == 0);

    // quick settings
    r.bt(BtEvent::Status(true, Some(80)));
    r.drag((300.0, 10.0), (300.0, 200.0));
    r.check("quick settings come down from the top", |a| a.get_quick());
    r.shot("quick-settings");
    r.tap(16.0 + 277.0, 80.0);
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

    // a preset button that opens a page, and another color
    let row = |a: &App, k: &str| (0..a.get_settings().row_count()).find(|i| a.get_settings().row_data(*i).is_some_and(|r| r.key == k)).unwrap() as i32;
    r.a().invoke_go(Page::Settings);
    r.a().invoke_pick_setting(row(&r.a(), "button2"), 4);
    r.a().invoke_pick_setting(row(&r.a(), "accent"), 2);
    r.check("a button can open a page", |a| a.get_settings().row_data(row(a, "button2") as usize).unwrap().value == "Weather");
    r.a().set_setting_sel(row(&r.a(), "button2")); r.a().set_knob_mode(true);
    r.shot("settings-buttons");
    r.input(Input::Preset(2, true)); r.input(Input::Preset(2, false));
    r.check("and does", |a| a.get_page() == Page::Weather);
    r.shot("weather-blue");
    r.a().invoke_go(Page::Settings);
    r.a().invoke_pick_setting(row(&r.a(), "accent"), -2);
    r.a().invoke_go(Page::Home);

    if app.is_some() {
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
        // a newer version of this app, by way of the phone
        let value = move |a: &App| a.get_settings().row_data(row(a, "update") as usize).unwrap().value.to_string();
        let press_update = |r: &Rig| r.a().invoke_pick_setting(row(&r.a(), "update"), 0);
        let release = |v: &str| { let _ = crate::net::get_bytes_within(&format!("{}/release?version={v}", std::env::var("THINGREVIVED_API").unwrap().trim_end_matches("/api")), 100, 20); };
        r.a().invoke_go(Page::Settings);
        press_update(&r);
        r.check("with nothing released, this is the newest", |a| value(a) == "Look again");
        release("0.0.1");
        press_update(&r);
        r.check("an older version is not offered", |a| value(a) == "Look again");
        release("99.0.0");
        press_update(&r);
        r.check("a newer version is offered", |a| value(a) == "Install");
        r.a().set_setting_sel(row(&r.a(), "update")); r.a().set_knob_mode(true);
        r.shot("update");
        press_update(&r);
        r.check("it is fetched in parts", |a| value(a) == "43%" || value(a) == "87%");
        // all of it has come, and a computer has no system that could take it
        r.check("and without the system's check it is not used", |a| value(a) == "Try again");
        let got = std::fs::metadata(std::path::Path::new(&std::env::var("THINGREVIVED_STATE").unwrap()).join("update.new/app.gz")).map_or(0, |m| m.len());
        r.check("every part of it arrived", move |_| got == 300_000);
        r.a().set_knob_mode(false);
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
    r.a().invoke_pick_setting(0, 0);
    r.check("unlinking asks first", |a| a.get_linked() && slint::Model::row_data(&a.get_settings(), 0).unwrap().value == "Press again to confirm");
    r.a().invoke_pick_setting(0, 0);
    r.check("then unlinks", |a| !a.get_linked());
    if app.is_some() {
        // any player on the phone, told by the app
        let glass = |on: bool, at: u32| { phone(serde_json::json!({"set": {"title": "Glasshouse"}})); phone(serde_json::json!({"news": "playing", "app": "YouTube Music", "title": "Glasshouse", "artist": "Rook & Wren", "album": "Night Bus", "at": at, "length": 187000, "on": on, "seek": true})); };
        glass(true, 60_000);
        r.check("another player shows by name", |a| a.get_device_name() == "YouTube Music" && a.get_seekable());
        r.a().set_player_open(true);
        r.run(400);
        r.tap(418.0, 246.0);
        r.check("and can be paused", |a| !a.get_playing() && phone(serde_json::json!({"set": {}})).contains(r#""do":"pause""#));
        r.tap(423.0, 178.0);
        r.check("and moved along", |a| a.get_progress() > 0.45 && phone(serde_json::json!({"set": {}})).contains(r#""do":"seek""#));
        glass(true, 60_000);
    } else {
        r.bt(BtEvent::Media(avrcp::Event::Song(avrcp::Song { title: "Glasshouse".into(), artist: "Rook & Wren".into(), album: "Night Bus".into(), duration_ms: 187_000, art_handle: String::new() })));
        r.bt(BtEvent::Media(avrcp::Event::Position(60_000, 187_000, true)));
    }
    r.check("Bluetooth alone still shows the song", |a| a.get_title() == "Glasshouse" && a.get_playing());
    r.check("and finds its cover", |a| a.get_has_cover());
    r.a().invoke_go(Page::Home);
    r.shot("bluetooth-only-home");
    r.a().set_player_open(true);
    r.shot("bluetooth-only-player");
    println!("{} pictures, {} failed", r.n, r.failed);
    std::process::exit(if r.failed == 0 { 0 } else { 1 });
}
