//! The app: one state on the UI thread, worker threads for anything that can wait.
//!
//! Rule that keeps it smooth: nothing here blocks. Network, decoding and disk happen on workers,
//! which hand results back with `ui(..)`. Presses change the screen first and the phone second.
use crate::art::{self, Art, Turn, Want};
use crate::bt::{avrcp, hid, Bt, BtEvent};
use crate::device;
use crate::input::Input;
use crate::lyrics::{self, Lyrics};
use crate::models::{card, clock, Cards, Grid, Songs, CARD, RESULT};
use crate::settings::{load, offset_label, save, Place, Preset, Settings};
use crate::spotify::auth::{Link, LinkEvent, Server};
use crate::spotify::{Device as Player, Error, Item, Paged, Playback, Res, Song, Spotify};
use crate::weather::{self, Weather};
use crate::{perf, App, Day, Device, MainWindow, Page, Setting, SetupStep, Sheet, Shelf};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use slint::{Color, ComponentHandle, Global, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAME: &str = "ThingRevived";
const LIKED: &str = "thing:liked";
const LINK_CARD: &str = "thing:link";

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

/// Runs on the UI thread with the state. Safe to call from any thread.
pub fn ui(f: impl FnOnce(&mut State) + Send + 'static) { let _ = slint::invoke_from_event_loop(move || with(f)); }
fn with(f: impl FnOnce(&mut State)) { STATE.with(|s| if let Ok(mut s) = s.try_borrow_mut() { if let Some(s) = s.as_mut() { f(s) } }) }

type Job = Box<dyn FnOnce() + Send>;
fn workers(n: usize, name: &str) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for i in 0..n {
        let rx = rx.clone();
        std::thread::Builder::new().name(format!("{name}-{i}")).spawn(move || loop {
            let j = rx.lock().unwrap().recv();
            match j { Ok(j) => j(), Err(_) => return }
        }).unwrap();
    }
    tx
}

/// Where playback stood at a moment, so the bar moves between updates without asking anyone.
#[derive(Clone, Copy)]
struct Clock { ms: u32, at: Instant, playing: bool, length: u32 }
impl Default for Clock { fn default() -> Self { Self { ms: 0, at: Instant::now(), playing: false, length: 0 } } }
impl Clock {
    fn now(&self) -> u32 {
        let t = self.ms + if self.playing { self.at.elapsed().as_millis() as u32 } else { 0 };
        if self.length > 0 { t.min(self.length) } else { t }
    }
    fn set(&mut self, ms: u32, length: u32, playing: bool) { *self = Self { ms, at: Instant::now(), playing, length }; }
}

#[derive(Default)]
struct BtSide { phone: Option<String>, song: avrcp::Song, clock: Clock, shuffle: Option<bool>, repeat: Option<u8>, media: bool }

/// The last library seen, so the home page is full the moment the screen lights.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Cache { recent: Vec<Item>, playlists: Vec<Item>, albums: Vec<Item>, artists: Vec<Item>, top: Vec<Item> }

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Heard { title: String, artist: String, art: String }

#[derive(Default)]
struct Tab { items: Vec<Item>, next: Option<String>, loaded: bool, busy: bool, epoch: u64 }

struct Open { item: Item, next: Option<String>, busy: bool }

pub struct State {
    window: slint::Weak<MainWindow>,
    pub spotify: Spotify,
    pub settings: Settings,
    bt: Option<Bt>,
    art: Art,
    pool: Sender<Job>,
    orders: Sender<Job>,
    poll: Sender<()>,
    pace: Arc<AtomicU64>,
    polling: Arc<AtomicBool>,

    side: BtSide,
    sp: Playback,
    sp_clock: Clock,
    hold: Option<Instant>,
    shown_song: String,
    shown_art: String,
    online: bool,

    cache: Cache,
    heard: Vec<Heard>,
    tabs: [Tab; 3],
    grid: Rc<Grid>,
    liked: Rc<Songs>,
    liked_next: Option<String>,
    liked_loaded: bool,
    songs: Rc<Songs>,
    queue: Rc<Songs>,
    open: Option<Open>,
    trail: Vec<Page>,
    generation: u64,
    results: Vec<Item>,
    places: Vec<Place>,
    entry: bool,
    devices: Vec<Player>,
    waiting: Option<Value>,

    lyrics: Option<Lyrics>,
    lyrics_key: String,
    nudge: i32,

    server: Option<Server>,
    confirm: Option<(String, Instant)>,
    held: Option<(u8, Instant)>,
    top_down: Option<Instant>,
    touched: Instant,
    /// when the sleep timer pauses the music, and the minutes it was set to
    sleep: Option<(Instant, i32)>,
    log_perf: bool,
    screen: device::Screen,
    weather: Weather,
    /// things that failed for want of a connection, and when to try again
    again: HashMap<&'static str, Instant>,
    timers: HashMap<&'static str, Timer>,
}

impl State {
    fn on<R>(&self, f: impl FnOnce(&App) -> R) -> Option<R> { self.window.upgrade().map(|w| f(&App::get(&w))) }
    fn page(&self) -> Page { self.on(|a| a.get_page()).unwrap_or(Page::Home) }
    fn linked(&self) -> bool { self.spotify.linked() }
    fn later(&mut self, name: &'static str, ms: u64, f: impl FnOnce(&mut State) + 'static) {
        let mut f = Some(f);
        self.timers.entry(name).or_default().start(TimerMode::SingleShot, Duration::from_millis(ms), move || if let Some(f) = f.take() { with(f) });
    }
    fn job(&self, f: impl FnOnce() + Send + 'static) { let _ = self.pool.send(Box::new(f)); }
    pub fn toast(&mut self, t: &str) {
        self.on(|a| { a.set_toast(t.into()); a.set_toast_shown(true); });
        self.later("toast", 2600, |s| { s.on(|a| a.set_toast_shown(false)); });
    }
    fn failed(&mut self, e: &Error) {
        if let Error::Other(d) = e { eprintln!("spotify: {d}"); }
        self.toast(&e.to_string());
        if *e == Error::Unlinked { self.sync_link(); }
    }
    /// A library request on a worker, its answer back on the UI thread.
    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Spotify) -> Res<T> + Send + 'static, then: impl FnOnce(&mut State, Res<T>) + Send + 'static) {
        let sp = self.spotify.clone();
        self.job(move || { let r = f(&sp); ui(move |s| then(s, r)); });
    }
    /// A player request. These go out one at a time, in the order they were pressed.
    fn order(&mut self, f: impl FnOnce(&Spotify) -> Res<()> + Send + 'static) {
        self.hold = Some(Instant::now() + Duration::from_millis(1400));
        let (sp, poll) = (self.spotify.clone(), self.poll.clone());
        let _ = self.orders.send(Box::new(move || {
            let r = f(&sp);
            std::thread::sleep(Duration::from_millis(250)); // Spotify needs a moment before it reports the change
            let _ = poll.send(());
            if let Err(e) = r { ui(move |s| { s.hold = None; if e == Error::NoDevice { s.choose_device(None) } else { s.failed(&e) } }); }
        }));
    }

    // ---- what is playing ------------------------------------------------------------------

    fn from_spotify(&self) -> bool { self.linked() && self.sp.song.is_some() }
    fn clock(&self) -> Clock { if self.from_spotify() { self.sp_clock } else { self.side.clock } }

    fn on_playback(&mut self, r: Res<Playback>, asked: Instant) {
        self.polling.store(false, Ordering::Relaxed);
        let p = match r { Ok(p) => p, Err(e) => { if e == Error::Unlinked { self.sync_link(); } return; } };
        let held = self.hold.is_some_and(|h| h > Instant::now());
        let same = self.sp.song.as_ref().map(|s| &s.uri) == p.song.as_ref().map(|s| &s.uri);
        if held && same {
            // our own press is newer than this answer
            self.sp.device = p.device;
            self.sp.context = p.context;
        } else {
            let lag = (asked.elapsed().as_millis() / 2) as u32;
            let len = p.song.as_ref().map_or(0, |s| s.ms);
            let fresh = p.progress + if p.playing { lag } else { 0 };
            // small differences are network noise; stepping back would make the bar twitch
            if !same || p.playing != self.sp_clock.playing || fresh.abs_diff(self.sp_clock.now()) > 700 { self.sp_clock.set(fresh, len, p.playing); }
            self.sp = p;
        }
        if let Some(d) = &self.sp.device { if !d.id.is_empty() && self.settings.last_device != d.id { self.settings.last_device = d.id.clone(); self.settings.save(); } }
        self.show_playing();
    }

    fn on_media(&mut self, e: avrcp::Event) {
        match e {
            avrcp::Event::Song(s) => {
                self.side.clock.set(0, s.duration_ms, self.side.clock.playing);
                self.side.song = s;
                if self.linked() { let _ = self.poll.send(()); } // the phone tells us first, so Spotify is asked at once
                self.want_lyrics();
            }
            avrcp::Event::Position(ms, len, playing) => {
                let c = &mut self.side.clock;
                if playing != c.playing || ms.abs_diff(c.now()) > 400 || len != c.length { c.set(ms, len, playing); }
            }
            avrcp::Event::Settings { shuffle, repeat } => { self.side.shuffle = shuffle; self.side.repeat = repeat; }
        }
        self.show_playing();
    }

    fn show_playing(&mut self) {
        let sp = self.from_spotify();
        let (key, title, artist, album, art) = if sp {
            let s = self.sp.song.as_ref().unwrap();
            (s.uri.clone(), s.title.clone(), s.artist.clone(), s.album.clone(), s.art.clone())
        } else {
            let s = &self.side.song;
            (format!("bt:{}:{}", s.artist, s.title), s.title.clone(), s.artist.clone(), s.album.clone(), String::new())
        };
        let has = !title.is_empty();
        let c = self.clock();
        self.on(|a| {
            a.set_has_track(has);
            a.set_playing(c.playing && has);
            if sp {
                a.set_shuffle(self.sp.shuffle); a.set_repeat(self.sp.repeat.as_str().into());
                let d = self.sp.device.clone().unwrap_or_default();
                a.set_device_name(d.name.into()); a.set_device_kind(d.kind.into());
                if !a.get_volume_shown() { a.set_volume(d.volume); }
            } else {
                a.set_shuffle(self.side.shuffle.unwrap_or(false));
                a.set_repeat(match self.side.repeat { Some(2) => "track", Some(3 | 4) => "context", _ => "off" }.into());
                a.set_device_name(self.side.phone.clone().unwrap_or_default().into()); a.set_device_kind("Smartphone".into());
            }
            a.set_modes(sp || self.side.shuffle.is_some() || self.side.repeat.is_some());
            a.set_volume_supported(!sp || self.sp.device.as_ref().is_some_and(|d| d.can_volume));
        });
        if key != self.shown_song {
            self.shown_song = key.clone();
            self.on(|a| { a.set_title(title.as_str().into()); a.set_artist(artist.as_str().into()); a.set_album(album.as_str().into()); a.set_progress(0.0); });
            let uri = if sp { key.as_str() } else { "" };
            for m in [&self.songs, &self.liked, &self.queue] { m.set_current(uri); }
            if sp {
                self.show_cover(art);
                let u = key.clone();
                self.ask(move |s| s.saved(&u), move |s, r| if let Ok(on) = r { if s.shown_song == key { s.on(|a| a.set_liked(on)); } });
                self.look_ahead();
            } else if has {
                self.show_cover(String::new());
                self.remember(Heard { title: title.clone(), artist: artist.clone(), art: String::new() });
                self.want_cover(title, artist, album);
            } else { self.show_cover(String::new()); }
        }
        self.tick();
    }

    /// Bluetooth gives no picture, so it is looked up by name. The song is often known before the
    /// internet is.
    fn want_cover(&mut self, title: String, artist: String, album: String) {
        if !self.online { return self.retry("cover"); }
        let key = self.shown_song.clone();
        self.job(move || {
            let r = art::find_cover(&title, &artist, &album);
            ui(move |s| {
                let now = s.shown_song == key;
                match r {
                    Ok(Some(found)) => { if now { s.show_cover(found.clone()); } s.remember(Heard { title, artist, art: found }); }
                    Ok(None) => {}
                    Err(_) => if now { s.retry("cover"); }
                }
            });
        });
    }

    fn cover_again(&mut self) {
        if self.from_spotify() || self.side.song.title.is_empty() { return; }
        let s = self.side.song.clone();
        self.want_cover(s.title, s.artist, s.album);
    }

    /// Next covers are fetched and decoded before they are needed, so a skip shows them at once.
    fn look_ahead(&mut self) {
        self.ask(|s| s.queue(), |s, r| if let Ok(q) = r {
            for n in q.iter().take(2) { for size in [320, 56] { s.art.load(Want { url: n.art.clone(), size, round: false }, Turn::Now, |_| {}); } }
            s.set_queue(q);
        });
    }
    fn set_queue(&mut self, q: Vec<Song>) {
        self.queue = Songs::new(&self.art, true, q, "");
        let m = self.queue.clone();
        self.on(|a| { a.set_queue_count(m.row_count() as i32); a.set_queue(ModelRc::from(m)); a.set_queue_sel(0); });
    }

    fn show_cover(&mut self, url: String) {
        if url == self.shown_art && !url.is_empty() { return; }
        self.shown_art = url.clone();
        if url.is_empty() { self.on(|a| { a.set_has_cover(false); a.set_tint(Color::from_rgb_u8(38, 48, 44)); }); return; }
        let big = Want { url: url.clone(), size: 320, round: false };
        let small = Want { url: url.clone(), size: 56, round: false };
        if let (Some(b), Some(s)) = (self.art.cached(&big), self.art.cached(&small)) { self.put_cover(b, s); return; }
        // the old cover stays up while the new one is on its way, but not for long
        let u = url.clone();
        self.later("cover", 1200, move |s| if s.shown_art == u { s.on(|a| a.set_has_cover(false)); });
        let art = self.art.clone();
        self.art.load(big, Turn::Now, move |b| art.load(small, Turn::Now, move |sm| ui(move |s| if s.shown_art == url { s.timers.remove("cover"); s.put_cover(b, sm); })));
    }
    fn put_cover(&mut self, big: art::Pixels, small: art::Pixels) {
        let (r, g, b) = art::tint(&small);
        self.on(|a| { a.set_cover(Image::from_rgba8(big)); a.set_cover_small(Image::from_rgba8(small)); a.set_tint(Color::from_rgb_u8(r, g, b)); a.set_has_cover(true); });
    }

    fn remember(&mut self, mut h: Heard) {
        if self.linked() { return; }
        if h.art.is_empty() { if let Some(x) = self.heard.iter().find(|x| x.title == h.title && x.artist == h.artist) { h.art = x.art.clone(); } }
        self.heard.retain(|x| x.title != h.title || x.artist != h.artist);
        self.heard.insert(0, h);
        self.heard.truncate(20);
        save("heard.json", &self.heard);
        self.show_home();
    }

    /// Ten times a second: move the bar, the times and the lyric line, touching only what changed.
    fn tick(&mut self) {
        let c = self.clock();
        let ms = c.now();
        self.on(|a| {
            let p = if c.length > 0 { ms as f32 / c.length as f32 } else { 0.0 };
            // the bar is 384 px wide: smaller steps would redraw the screen for nothing
            if (p - a.get_progress()).abs() * 384.0 >= 1.0 { a.set_progress(p); }
            let e = clock(ms);
            if a.get_elapsed() != e.as_str() {
                a.set_elapsed(e.into());
                a.set_remaining(if c.length > 0 { format!("-{}", clock(c.length - ms.min(c.length))).into() } else { Default::default() });
            }
            if a.get_lyrics_open() {
                if let Some(l) = self.lyrics.as_ref().filter(|l| l.synced) {
                    let i = lyrics::line_at(&l.lines, self.side.clock.now() as i64 + self.offset() as i64);
                    if i != a.get_line() { a.set_line(i); }
                }
            }
        });
        let left = c.length.saturating_sub(ms) as u64;
        let slow = if self.side.media { 15_000 } else { 4_000 };
        self.pace.store(if c.playing { slow.min(left + 350) } else { slow * 2 }, Ordering::Relaxed);
    }

    // ---- lyrics ---------------------------------------------------------------------------

    fn offset(&self) -> i32 { self.settings.lyrics_ms + self.settings.song_offset(&self.lyrics_key) + self.nudge }
    fn show_offset(&self) {
        self.on(|a| {
            a.set_sync_label(offset_label(self.offset()).into());
            a.set_sync_total(format!("All songs: {}", offset_label(self.settings.lyrics_ms).to_lowercase()).into());
        });
    }
    /// Looked up from the phone's own song details only; see `lyrics.rs` for why.
    fn want_lyrics(&mut self) {
        let song = self.side.song.clone();
        let key = lyrics::key(&song);
        if key == self.lyrics_key && self.lyrics.is_some() { return; }
        self.keep_nudge();
        self.lyrics_key = key.clone();
        self.lyrics = None;
        let note = if song.title.is_empty() { "Lyrics appear when your phone is playing" } else { "Looking for lyrics" };
        self.on(|a| { a.set_line_count(0); a.set_line(-1); a.set_lyrics_synced(false); a.set_sync_mode(false); a.set_lyrics_note(note.into()); });
        self.show_offset();
        if song.title.is_empty() || !self.online { return; }
        self.job(move || {
            let r = lyrics::fetch(&song);
            ui(move |s| {
                if s.lyrics_key != key { return; }
                match r {
                    Ok(Some(l)) => {
                        let lines: Vec<slint::SharedString> = l.lines.iter().map(|x| x.1.as_str().into()).collect();
                        s.on(|a| { a.set_lyrics_synced(l.synced); a.set_line_count(lines.len() as i32); a.set_lines(ModelRc::new(VecModel::from(lines))); });
                        s.lyrics = Some(l);
                        s.tick();
                    }
                    Ok(None) => { s.on(|a| a.set_lyrics_note("No lyrics for this song".into())); }
                    Err(e) => { eprintln!("lyrics: {e}"); s.retry("lyrics"); s.on(|a| a.set_lyrics_note("Couldn't reach the lyrics service".into())); }
                }
            });
        });
    }
    fn nudge(&mut self, steps: i32) { self.nudge = (self.nudge + steps * 100).clamp(-15_000, 15_000); self.show_offset(); self.tick(); }
    fn keep_nudge(&mut self) {
        if self.nudge == 0 { return; }
        let v = self.settings.song_offset(&self.lyrics_key) + self.nudge;
        self.settings.set_song_offset(&self.lyrics_key.clone(), v);
        self.nudge = 0;
        self.settings.save();
    }
    fn save_sync(&mut self, all: bool) {
        if all { self.settings.lyrics_ms = (self.settings.lyrics_ms + self.nudge).clamp(-10_000, 10_000); self.nudge = 0; self.settings.save(); } else { self.keep_nudge(); }
        self.show_offset();
        self.on(|a| a.set_sync_mode(false));
        self.toast(if all { "Saved for all songs" } else { "Saved for this song" });
    }

    // ---- transport ------------------------------------------------------------------------

    fn remote(&self, k: hid::Key) -> bool { self.bt.as_ref().is_some_and(|b| b.remote.press(k)) }
    fn play_pause(&mut self) {
        let sp = self.from_spotify();
        let on = !self.clock().playing;
        if sp {
            let now = self.sp_clock.now();
            let len = self.sp_clock.length;
            self.sp_clock.set(now, len, on);
            self.sp.playing = on;
            self.order(move |s| if on { s.resume() } else { s.pause() });
        } else if self.linked() && self.side.song.title.is_empty() {
            self.play(json!({})); // nothing anywhere: carry on where Spotify left off
        } else if self.remote(hid::Key::PlayPause) {
            let c = self.side.clock;
            self.side.clock.set(c.now(), c.length, on);
            if let Some(b) = &self.bt { b.media(avrcp::Command::Expect { playing: on }); }
        } else { self.no_phone(); }
        self.show_playing();
    }
    fn no_phone(&mut self) { self.toast(if self.side.phone.is_some() { "Your phone isn't connected" } else { "Pair a phone in Settings" }); }
    fn skip(&mut self, forward: bool) {
        if self.from_spotify() {
            if !forward && self.sp_clock.now() > 3000 { return self.seek(0.0); }
            if forward { let n = self.queue.items.borrow().first().cloned(); if let Some(n) = n { self.preview(n); } self.show_playing(); }
            self.order(move |s| if forward { s.next() } else { s.previous() });
        } else if !self.remote(if forward { hid::Key::Next } else { hid::Key::Previous }) { self.no_phone(); }
    }
    /// Shows a song before Spotify confirms it, so a press answers in one frame.
    fn preview(&mut self, n: Song) {
        self.sp_clock.set(0, n.ms, true);
        self.sp.song = Some(n);
        self.sp.playing = true;
    }
    fn seek(&mut self, to: f32) {
        if !self.from_spotify() { return; }
        let len = self.sp_clock.length;
        let ms = (len as f32 * to) as u32;
        let playing = self.sp_clock.playing;
        self.sp_clock.set(ms, len, playing);
        self.tick();
        self.order(move |s| s.seek(ms));
    }
    fn set_modes(&mut self, shuffle: Option<bool>, repeat: Option<&'static str>) {
        if self.from_spotify() {
            if let Some(on) = shuffle { self.sp.shuffle = on; self.order(move |s| s.shuffle(on)); }
            if let Some(m) = repeat { self.sp.repeat = m.into(); self.order(move |s| s.repeat(m)); }
        } else if let (Some(b), true) = (&self.bt, self.side.shuffle.is_some() || self.side.repeat.is_some()) {
            if let Some(on) = shuffle { self.side.shuffle = Some(on); b.media(avrcp::Command::Set { attr: avrcp::SETTING_SHUFFLE, value: if on { 2 } else { 1 } }); }
            if let Some(m) = repeat { let v = match m { "track" => 2, "context" => 3, _ => 1 }; self.side.repeat = Some(v); b.media(avrcp::Command::Set { attr: avrcp::SETTING_REPEAT, value: v }); }
        } else { self.toast("Your phone doesn't offer that over Bluetooth"); }
        self.show_playing();
    }
    fn like(&mut self) {
        let Some(song) = self.sp.song.clone().filter(|_| self.from_spotify()) else { return };
        let on = !self.on(|a| a.get_liked()).unwrap_or(false);
        self.on(|a| a.set_liked(on));
        self.save_item(song.uri, on);
        self.liked_loaded = false;
    }
    fn save_item(&mut self, uri: String, on: bool) {
        let shown = self.shown_song == uri;
        self.ask(move |s| s.save(&uri, on), move |s, r| match r {
            Ok(()) => s.toast(if on { "Added to your library" } else { "Removed from your library" }),
            Err(e) => { if shown { s.on(|a| a.set_liked(!on)); } s.failed(&e) }
        });
    }
    fn turn_volume(&mut self, steps: i32) {
        let by = steps * self.settings.volume_step;
        let web = self.from_spotify() && self.sp.device.as_ref().is_some_and(|d| d.can_volume);
        if web {
            let v = (self.on(|a| a.get_volume()).unwrap_or(0) + by).clamp(0, 100);
            self.on(|a| { a.set_volume(v); a.set_volume_shown(true); });
            if let Some(d) = self.sp.device.as_mut() { d.volume = v; }
            // a fast turn sends its end point, not every step
            self.later("volume", 140, move |s| s.order(move |p| p.volume(v)));
            self.later("volume-hide", 1500, |s| { s.on(|a| a.set_volume_shown(false)); });
        } else {
            let k = if steps > 0 { hid::Key::VolumeUp } else { hid::Key::VolumeDown };
            let mut ok = false;
            for _ in 0..steps.abs().min(6) { ok = self.remote(k); }
            self.toast(if ok { if steps > 0 { "Volume up" } else { "Volume down" } } else { "This device sets its own volume" });
        }
    }

    // ---- starting music -------------------------------------------------------------------

    fn play(&mut self, body: Value) {
        if !self.linked() { return self.toast("Link Spotify in Settings to start music here"); }
        let fallback = self.settings.last_device.clone();
        self.waiting = Some(body.clone());
        self.order(move |s| s.play(body, &fallback));
    }
    fn play_song(&mut self, list: Vec<Song>, i: usize, context: Option<String>) {
        let Some(n) = list.get(i).cloned() else { return };
        let body = match context {
            Some(c) => json!({"context_uri": c, "offset": {"uri": n.uri}}),
            None => json!({"uris": list[i..].iter().take(100).map(|s| &s.uri).collect::<Vec<_>>()}),
        };
        self.preview(n);
        self.play(body);
        self.show_playing();
    }
    fn play_open(&mut self, shuffle: bool) {
        let uri = if let Some(o) = &self.open { o.item.uri.clone() } else { return };
        let was = self.sp.shuffle;
        let fallback = self.settings.last_device.clone();
        let body = json!({"context_uri": uri});
        self.waiting = Some(body.clone());
        self.order(move |s| { s.play(body, &fallback)?; if shuffle != was { s.shuffle(shuffle)?; } Ok(()) });
        self.sp.shuffle = shuffle;
        self.on(|a| a.set_player_open(true));
    }
    fn play_track(&mut self, i: usize) {
        if self.page() == Page::Library {
            let l = self.liked.items.borrow().clone();
            return self.play_song(l, i, None);
        }
        let l = self.songs.items.borrow().clone();
        let Some(uri) = l.get(i).map(|s| s.uri.clone()) else { return };
        if !uri.starts_with("spotify:track:") && !uri.starts_with("spotify:episode:") { return self.open_uri(&uri); }
        let ctx = self.open.as_ref().map(|o| o.item.uri.clone());
        self.play_song(l, i, ctx);
    }
    fn play_queue(&mut self, i: usize) {
        let l = self.queue.items.borrow().clone();
        let Some(n) = l.get(i).cloned() else { return };
        let ctx = self.sp.context.clone();
        let rest: Vec<String> = l[i..].iter().take(50).map(|s| s.uri.clone()).collect();
        let uri = n.uri.clone();
        self.preview(n);
        self.on(|a| a.set_sheet(Sheet::None));
        self.order(move |s| {
            // stay in the album or playlist when the song belongs to it; a hand-queued song does not
            if !ctx.is_empty() && s.play(json!({"context_uri": ctx, "offset": {"uri": uri}}), "").is_ok() { return Ok(()); }
            s.play(json!({"uris": rest}), "")
        });
        self.show_playing();
    }

    // ---- devices --------------------------------------------------------------------------

    fn choose_device(&mut self, then: Option<Value>) {
        if !self.linked() { return self.toast("Sound plays from your phone"); }
        if then.is_some() { self.waiting = then; }
        self.on(|a| { a.set_sheet(Sheet::Devices); a.set_device_sel(0); });
        self.ask(|s| s.devices(), |s, r| match r {
            Ok(d) => {
                let v: Vec<Device> = d.iter().map(|d| Device { id: d.id.as_str().into(), name: d.name.as_str().into(), kind: d.kind.as_str().into(), active: d.active }).collect();
                s.devices = d;
                s.on(|a| a.set_devices(ModelRc::new(VecModel::from(v))));
            }
            Err(e) => s.failed(&e),
        });
    }
    fn pick_device(&mut self, id: String) {
        let Some(d) = self.devices.iter().find(|d| d.id == id).cloned() else { return };
        self.settings.last_device = id.clone();
        self.settings.save();
        let start = if self.sp.song.is_none() || !self.clock().playing { self.waiting.take() } else { None };
        self.sp.device = Some(Player { active: true, ..d });
        self.on(|a| a.set_sheet(Sheet::None));
        self.order(move |s| match start { Some(b) => { s.transfer(&id, false)?; std::thread::sleep(Duration::from_millis(400)); s.play(b, &id) } None => s.transfer(&id, true) });
        self.show_playing();
    }

    // ---- home and library -----------------------------------------------------------------

    fn show_home(&mut self) {
        let mut shelves: Vec<(&str, Vec<Item>)> = Vec::new();
        if self.linked() {
            let c = &self.cache;
            let mut mine = c.playlists.clone();
            mine.insert(0, Item { uri: LIKED.into(), title: "Liked songs".into(), sub: "Playlist".into(), ..Default::default() });
            mine.truncate(20);
            for (t, v) in [("Jump back in", c.recent.clone()), ("Your playlists", mine), ("Your albums", c.albums.iter().take(20).cloned().collect()), ("Your top artists", c.top.clone()), ("Artists you follow", c.artists.iter().take(20).cloned().collect())] {
                if !v.is_empty() { shelves.push((t, v)); }
            }
        } else {
            let mut v: Vec<Item> = self.heard.iter().map(|h| Item { uri: format!("heard:{}", h.title), title: h.title.clone(), sub: h.artist.clone(), art: h.art.clone(), ..Default::default() }).collect();
            v.insert(0, Item { uri: LINK_CARD.into(), title: "Link Spotify".into(), sub: "Playlists, albums, search".into(), ..Default::default() });
            shelves.push(("Played lately", v));
        }
        let v: Vec<Shelf> = shelves.into_iter().map(|(t, i)| Shelf { title: t.into(), cards: ModelRc::from(Cards::new(&self.art, CARD, i)) }).collect();
        self.on(|a| a.set_shelves(ModelRc::new(VecModel::from(v))));
    }

    /// Fills the home page, one shelf at a time, and writes what it found for the next start.
    pub fn refresh_library(&mut self) {
        if !self.linked() || !self.online { return; }
        fn got(s: &mut State, r: Res<Vec<Item>>, put: impl FnOnce(&mut Cache) -> &mut Vec<Item>) {
            match r {
                Ok(v) => { let slot = put(&mut s.cache); if *slot != v { *slot = v; save("library.json", &s.cache); s.later("home", 250, |s| s.show_home()); } }
                Err(e) => { eprintln!("library: {e:?}"); if e == Error::Unlinked { s.sync_link(); } else { s.retry("library"); } }
            }
        }
        self.ask(|s| s.recent(), |s, r| got(s, r, |c| &mut c.recent));
        self.ask(|s| s.top_artists(), |s, r| got(s, r, |c| &mut c.top));
        for t in 0..3 { self.tabs[t] = Tab { epoch: self.tabs[t].epoch + 1, ..Default::default() }; self.load_tab(t); }
    }

    fn load_tab(&mut self, t: usize) {
        if self.tabs[t].busy || (self.tabs[t].loaded && self.tabs[t].next.is_none()) { return; }
        self.tabs[t].busy = true;
        let (next, epoch) = (self.tabs[t].next.clone(), self.tabs[t].epoch);
        self.ask(move |s| match t { 0 => s.playlists(next.as_deref()), 1 => s.albums(next.as_deref()), _ => s.artists(next.as_deref()) }, move |s, r: Res<Paged<Item>>| {
            if s.tabs[t].epoch != epoch { return; } // a refresh started since
            s.tabs[t].busy = false;
            match r {
                Ok(p) => {
                    let first = !s.tabs[t].loaded;
                    s.tabs[t].loaded = true;
                    s.tabs[t].next = p.next;
                    s.tabs[t].items.extend(p.items.clone());
                    if first {
                        let slot = match t { 0 => &mut s.cache.playlists, 1 => &mut s.cache.albums, _ => &mut s.cache.artists };
                        if *slot != p.items { *slot = p.items; save("library.json", &s.cache); s.later("home", 250, |s| s.show_home()); }
                        if s.tab() == t { s.show_tab(t); }
                    } else if s.tab() == t { s.grid.extend(p.items); s.on(|a| a.set_grid_count(s.grid.items.borrow().len() as i32)); }
                }
                Err(e) => { s.on(|a| a.set_grid_loading(false)); if s.page() == Page::Library { s.failed(&e); } if e == Error::Unlinked { s.sync_link(); } else { s.retry("library"); } }
            }
        });
    }
    fn tab(&self) -> usize { self.on(|a| a.get_tab()).unwrap_or(0) as usize }
    fn show_tab(&mut self, t: usize) {
        self.on(|a| a.set_tab(t as i32));
        if t == 3 {
            self.show_liked();
            if !self.liked_loaded { self.load_liked(true); }
            return;
        }
        let items = if self.tabs[t].loaded { self.tabs[t].items.clone() } else { match t { 0 => self.cache.playlists.clone(), 1 => self.cache.albums.clone(), _ => self.cache.artists.clone() } };
        self.grid = Grid::new(&self.art, items);
        let g = self.grid.clone();
        let n = g.items.borrow().len() as i32;
        let loading = self.linked() && !self.tabs[t].loaded;
        let empty = if self.linked() { ["No playlists yet", "No saved albums yet", "You don't follow any artists yet"][t] } else { "Link Spotify in Settings to see your library here" };
        self.on(|a| { a.set_grid(ModelRc::from(g)); a.set_grid_count(n); a.set_grid_sel(0); a.set_grid_loading(loading); a.set_grid_empty(empty.into()); });
        if loading { self.load_tab(t); }
    }
    fn show_liked(&self) {
        let m = self.liked.clone();
        let (loading, linked) = (!self.liked_loaded, self.linked());
        self.on(|a| {
            a.set_track_count(m.row_count() as i32); a.set_tracks(ModelRc::from(m)); a.set_track_sel(0); a.set_tracks_loading(loading && linked);
            a.set_tracks_note(if linked { "Songs you like will show here" } else { "Link Spotify in Settings to see your liked songs" }.into());
        });
    }
    fn load_liked(&mut self, fresh: bool) {
        if !self.linked() || (!fresh && self.liked_next.is_none()) { return; }
        let next = if fresh { None } else { self.liked_next.take() };
        self.ask(move |s| s.liked(next.as_deref()), move |s, r| match r {
            Ok(p) => {
                s.liked_next = p.next;
                s.liked_loaded = true;
                let cur = s.shown_song.clone();
                if fresh { s.liked = Songs::new(&s.art, true, p.items, &cur); } else { s.liked.extend(p.items); }
                if s.page() == Page::Library && s.tab() == 3 { if fresh { s.show_liked(); } else { s.on(|a| a.set_track_count(s.liked.row_count() as i32)); } }
            }
            Err(e) => s.failed(&e),
        });
    }

    fn find(&self, uri: &str) -> Option<Item> {
        let c = &self.cache;
        [&c.recent, &c.playlists, &c.albums, &c.artists, &c.top, &self.results].into_iter().flatten().chain(self.tabs.iter().flat_map(|t| &t.items)).find(|i| i.uri == uri).cloned()
            .or_else(|| self.songs.items.borrow().iter().find(|s| s.uri == uri).map(|s| Item { uri: s.uri.clone(), title: s.title.clone(), sub: s.artist.clone(), art: s.art.clone(), art_small: s.art_small.clone() }))
    }

    pub fn open_uri(&mut self, uri: &str) {
        if uri == LINK_CARD { return self.begin_link(); }
        if uri == LIKED { self.go(Page::Library); return self.show_tab(3); }
        if uri.starts_with("heard:") { return self.toast("Link Spotify in Settings to play this from here"); }
        if let Some(i) = uri.strip_prefix("place:").and_then(|i| i.parse::<usize>().ok()) { return self.pick_place(i); }
        if uri.starts_with("spotify:track:") {
            let i = self.find(uri).unwrap_or_default();
            self.preview(Song { uri: uri.into(), title: i.title, artist: i.sub.trim_start_matches("Song, ").into(), art: i.art, art_small: i.art_small, ..Default::default() });
            self.play(json!({"uris": [uri]}));
            self.show_playing();
            self.on(|a| a.set_player_open(true));
            return;
        }
        match self.find(uri) {
            Some(i) => self.open_item(i),
            None => { let u = uri.to_string(); self.ask(move |s| s.open(&u), |s, r| match r { Ok(i) => s.open_item(i), Err(e) => s.failed(&e) }); }
        }
    }

    fn open_item(&mut self, i: Item) {
        let kind = i.kind().to_string();
        let artist = kind == "artist";
        self.songs = Songs::new(&self.art, kind != "album", vec![], "");
        let m = self.songs.clone();
        let w = Want { url: i.art.clone(), size: 150, round: artist };
        let now = self.art.cached(&w);
        self.on(|a| {
            { let mut d = card(&i, now.clone().map(Image::from_rgba8)); if artist { d.sub = "Albums and singles".into(); } a.set_detail(d); }
            if let Some(p) = &now { a.set_detail_art(Image::from_rgba8(p.clone())); let (r, g, b) = art::tint(p); a.set_detail_tint(Color::from_rgb_u8(r, g, b)); } else { a.set_detail_tint(Color::from_rgb_u8(38, 48, 44)); }
            a.set_detail_kind(match kind.as_str() { "album" => "Album", "artist" => "Artist", _ => "Playlist" }.into());
            a.set_tracks(ModelRc::from(m)); a.set_track_count(0); a.set_track_sel(-2); a.set_tracks_art(kind != "album");
            a.set_tracks_loading(true); a.set_tracks_note("Nothing here".into()); a.set_detail_saved(false);
        });
        if now.is_none() {
            let uri = i.uri.clone();
            self.art.load(w, Turn::Now, move |p| ui(move |s| if s.open.as_ref().is_some_and(|o| o.item.uri == uri) {
                let (r, g, b) = art::tint(&p);
                s.on(|a| { let mut d = a.get_detail(); d.has_art = true; a.set_detail(d); a.set_detail_art(Image::from_rgba8(p)); a.set_detail_tint(Color::from_rgb_u8(r, g, b)); });
            }));
        }
        let uri = i.uri.clone();
        self.open = Some(Open { item: i, next: None, busy: false });
        self.on(|a| a.set_player_open(false));
        self.go(Page::Detail);
        self.more_songs(true);
        let u = uri.clone();
        self.ask(move |s| s.saved(&u), move |s, r| if let Ok(on) = r { if s.open.as_ref().is_some_and(|o| o.item.uri == uri) { s.on(|a| a.set_detail_saved(on)); } });
    }
    fn more_songs(&mut self, first: bool) {
        let Some(o) = self.open.as_mut() else { return };
        if o.busy || (!first && o.next.is_none()) { return; }
        o.busy = true;
        let (item, next) = (o.item.clone(), o.next.clone());
        let uri = item.uri.clone();
        self.ask(move |s| {
            if item.kind() == "artist" {
                // Spotify no longer lists an artist's top songs for apps, so their records stand in
                return Ok(Paged { items: s.artist_albums(item.id())?.into_iter().map(|a| Song { uri: a.uri, title: a.title, artist: "Album".into(), art: a.art, art_small: a.art_small, ..Default::default() }).collect(), total: 0, next: None });
            }
            s.songs(&item, next.as_deref())
        }, move |s, r| {
            if s.open.as_ref().is_none_or(|o| o.item.uri != uri) { return; }
            if let Some(o) = s.open.as_mut() { o.busy = false; }
            match r {
                Ok(p) => {
                    if let Some(o) = s.open.as_mut() { o.next = p.next; }
                    if first { let cur = s.shown_song.clone(); s.songs = Songs::new(&s.art, s.songs.show_art, p.items, &cur); let m = s.songs.clone(); if s.page() == Page::Detail { s.on(|a| a.set_tracks(ModelRc::from(m))); } } else { s.songs.extend(p.items); }
                    let n = s.songs.row_count() as i32;
                    if s.page() == Page::Detail { s.on(|a| { a.set_track_count(n); a.set_tracks_loading(false); }); }
                }
                Err(e) => { s.on(|a| { a.set_tracks_loading(false); a.set_tracks_note(e.to_string().into()); }); }
            }
        });
    }

    // ---- moving around --------------------------------------------------------------------

    pub fn go(&mut self, p: Page) {
        let from = self.page();
        if self.entry && p != Page::Search { self.end_entry(); }
        self.on(|a| { a.set_player_open(false); a.set_lyrics_open(false); a.set_sheet(Sheet::None); });
        if from != p && from != Page::Setup { self.trail.push(from); if self.trail.len() > 12 { self.trail.remove(0); } }
        if p == Page::Home { self.trail.clear(); }
        self.on(|a| a.set_page(p));
        match p {
            Page::Library => self.show_tab(self.tab()),
            Page::Settings => self.show_settings(),
            Page::Detail => {
                let m = self.songs.clone();
                self.on(|a| { a.set_track_count(m.row_count() as i32); a.set_tracks_art(m.show_art); a.set_tracks(ModelRc::from(m)); });
            }
            _ => {}
        }
    }
    fn back(&mut self) {
        let Some((page, sheet, sync, lyr, player)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_sync_mode(), a.get_lyrics_open(), a.get_player_open())) else { return };
        if sheet != Sheet::None { self.on(|a| a.set_sheet(Sheet::None)); return; }
        if sync && lyr { self.keep_nudge(); self.on(|a| a.set_sync_mode(false)); return; }
        if player && lyr { self.on(|a| a.set_lyrics_open(false)); return; }
        if player { self.on(|a| a.set_player_open(false)); return; }
        if page == Page::Setup { return self.skip_link(); }
        match self.trail.pop() { Some(p) => { self.go(p); self.trail.pop(); } None if page == Page::Home => { self.on(|a| if a.get_has_track() { a.set_player_open(true) }); } None => self.go(Page::Home) }
    }

    pub fn input(&mut self, i: Input) {
        perf::input();
        let slept = self.on(|a| a.get_sheet() == Sheet::Saver).unwrap_or(false);
        self.touched = Instant::now();
        if slept && !matches!(i, Input::Knob(_) | Input::Top(_)) { self.on(|a| a.set_sheet(Sheet::None)); return; }
        match i {
            Input::Knob(n) => self.turn(if self.settings.knob_reversed { -n } else { n }),
            Input::Press => self.press(),
            Input::Back => self.back(),
            Input::Preset(n, true) => {
                self.held = Some((n, Instant::now()));
                self.later("held", 650, |s| if let Some((n, _)) = s.held.take() { s.store_preset(n); });
            }
            Input::Preset(n, false) => if self.held.take().is_some() { self.timers.remove("held"); self.play_preset(n); },
            Input::Top(true) => self.top_down = Some(Instant::now()),
            Input::Top(false) => if let Some(t) = self.top_down.take() {
                if t.elapsed() > Duration::from_millis(600) { self.go(Page::Settings); } else { self.on(|a| a.set_sheet(if a.get_sheet() == Sheet::Saver { Sheet::None } else { Sheet::Saver })); }
            },
        }
    }

    fn turn(&mut self, n: i32) {
        let Some((page, sheet, player, lyr, sync)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open(), a.get_lyrics_open(), a.get_sync_mode())) else { return };
        let step = |v: i32, lo: i32, len: i32| (v + n).clamp(lo, (len - 1).max(lo));
        if sheet == Sheet::Saver || (sheet == Sheet::None && player) { return if lyr && sync { self.nudge(n) } else { self.turn_volume(n) }; }
        self.on(|a| a.set_knob_mode(true));
        match (sheet, page) {
            (Sheet::Queue, _) => { self.on(|a| a.set_queue_sel(step(a.get_queue_sel(), 0, a.get_queue_count()))); }
            (Sheet::Devices, _) => { let l = self.devices.len() as i32; self.on(|a| a.set_device_sel(step(a.get_device_sel(), 0, l))); }
            (_, Page::Home) => { self.on(|a| {
                let m = a.get_shelves();
                let len = |i: i32| m.row_data(i as usize).map_or(0, |s| s.cards.row_count() as i32);
                let (mut s, mut c) = (a.get_home_shelf(), a.get_home_card());
                for _ in 0..n.abs() {
                    c += n.signum();
                    if c >= len(s) { if (s + 1) < m.row_count() as i32 { s += 1; c = 0; } else { c = (len(s) - 1).max(0); } }
                    if c < 0 { if s > 0 { s -= 1; c = (len(s) - 1).max(0); } else { c = 0; } }
                }
                a.set_home_shelf(s); a.set_home_card(c);
            }); }
            (_, Page::Library) if self.tab() == 3 => { self.on(|a| a.set_track_sel(step(a.get_track_sel(), 0, a.get_track_count()))); }
            (_, Page::Library) => { self.on(|a| a.set_grid_sel(step(a.get_grid_sel(), 0, a.get_grid_count()))); }
            (_, Page::Detail) => { self.on(|a| a.set_track_sel(step(a.get_track_sel(), -2, a.get_track_count()))); }
            (_, Page::Search) => { self.on(|a| a.set_result_sel(step(a.get_result_sel(), 0, a.get_result_count()))); }
            (_, Page::Settings) => { self.on(|a| a.set_setting_sel(step(a.get_setting_sel(), 0, a.get_settings().row_count() as i32))); }
            _ => {}
        }
    }

    fn press(&mut self) {
        let Some((page, sheet, player, lyr, sync, knob)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open(), a.get_lyrics_open(), a.get_sync_mode(), a.get_knob_mode())) else { return };
        if page == Page::Setup { if self.on(|a| a.get_step()) == Some(SetupStep::Confirm) { self.confirm_pin(true); } return; }
        if sheet == Sheet::None && player { return if lyr && sync { self.save_sync(false) } else { self.play_pause() }; }
        if !knob { return self.play_pause(); }
        match (sheet, page) {
            (Sheet::Queue, _) => { let i = self.on(|a| a.get_queue_sel()).unwrap_or(0); self.play_queue(i as usize) }
            (Sheet::Devices, _) => { let i = self.on(|a| a.get_device_sel()).unwrap_or(0); if let Some(d) = self.devices.get(i as usize) { let id = d.id.clone(); self.pick_device(id) } }
            (_, Page::Home) => { let u = self.on(|a| a.get_shelves().row_data(a.get_home_shelf() as usize).and_then(|s| s.cards.row_data(a.get_home_card() as usize)).map(|c| c.uri.to_string())).flatten(); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Library) if self.tab() < 3 => { let i = self.on(|a| a.get_grid_sel()).unwrap_or(0) as usize; let u = self.grid.items.borrow().get(i).map(|i| i.uri.clone()); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Library | Page::Detail) => match self.on(|a| a.get_track_sel()).unwrap_or(0) { -2 => self.play_open(false), -1 => self.play_open(true), i => self.play_track(i as usize) },
            (_, Page::Search) => { let u = self.on(|a| a.get_results().row_data(a.get_result_sel().max(0) as usize).map(|c| c.uri.to_string())).flatten(); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Settings) => { let i = self.on(|a| a.get_setting_sel()).unwrap_or(0); self.pick_setting(i as usize, 0) }
            _ => {}
        }
    }

    // ---- presets --------------------------------------------------------------------------

    fn play_preset(&mut self, n: u8) {
        match self.settings.presets.get(&n).cloned() {
            Some(p) if self.linked() => {
                self.toast(&format!("Playing {}", p.name));
                self.play(if p.uri.starts_with("spotify:track:") { json!({"uris": [p.uri]}) } else { json!({"context_uri": p.uri}) });
            }
            _ if !self.linked() => self.toast("Link Spotify in Settings to use the preset buttons"),
            _ => self.toast(&format!("Hold button {n} to keep what's playing on it")),
        }
    }
    fn store_preset(&mut self, n: u8) {
        if !self.linked() { return self.toast("Link Spotify in Settings to use the preset buttons"); }
        let open = (self.page() == Page::Detail && !self.on(|a| a.get_player_open()).unwrap_or(false)).then(|| self.open.as_ref().map(|o| (o.item.uri.clone(), o.item.title.clone()))).flatten();
        let playing = self.sp.song.as_ref().map(|s| {
            let c = &self.sp.context;
            match self.find(c) { Some(i) => (i.uri, i.title), None if c.starts_with("spotify:album:") => (c.clone(), s.album.clone()), None if c.starts_with("spotify:playlist:") => (c.clone(), "this playlist".into()), None => (s.uri.clone(), s.title.clone()) }
        });
        match open.or(playing) {
            Some((uri, name)) => { self.toast(&format!("Button {n} now plays {name}")); self.settings.presets.insert(n, Preset { uri, name }); self.settings.save(); }
            None => self.toast("Play or open something first"),
        }
    }

    // ---- search and typing ----------------------------------------------------------------

    fn key(&mut self, k: &str) {
        let mut q = self.on(|a| a.get_query().to_string()).unwrap_or_default();
        match k { "clear" => q.clear(), "back" => { q.pop(); } " " if q.is_empty() || q.ends_with(' ') => {} _ => if q.chars().count() < 60 { q.push_str(k) } }
        self.on(|a| { a.set_query(q.as_str().into()); a.set_searching(true); a.set_result_sel(-1); });
        self.generation += 1;
        if q.trim().is_empty() { return self.set_results(vec![]); }
        self.later("search", 320, |s| s.search());
    }
    fn search(&mut self) {
        let q = self.on(|a| a.get_query().trim().to_string()).unwrap_or_default();
        let gen = self.generation;
        if self.entry {
            self.job(move || {
                let r = weather::find(&q);
                ui(move |s| if s.generation == gen { s.places = r.unwrap_or_default(); let v = s.places.iter().enumerate().map(|(i, p)| Item { uri: format!("place:{i}"), title: p.name.clone(), sub: "Use this town".into(), ..Default::default() }).collect(); s.set_results(v); });
            });
            return;
        }
        if !self.linked() { self.on(|a| a.set_searching(false)); return self.toast("Link Spotify in Settings to search"); }
        self.ask(move |s| s.search(&q), move |s, r| if s.generation == gen { match r { Ok(v) => s.set_results(v), Err(e) => { s.set_results(vec![]); s.failed(&e) } } });
    }
    fn set_results(&mut self, v: Vec<Item>) {
        self.results = v.clone();
        let n = v.len() as i32;
        let m = Cards::new(&self.art, RESULT, v);
        self.on(|a| { a.set_results(ModelRc::from(m)); a.set_result_count(n); a.set_searching(false); });
    }
    fn begin_entry(&mut self) { self.go(Page::Search); self.entry = true; self.on(|a| { a.set_entry_title("Type your town for the weather".into()); a.set_query("".into()); }); self.set_results(vec![]); }
    fn end_entry(&mut self) { self.entry = false; self.on(|a| { a.set_entry_title("".into()); a.set_query("".into()); }); self.set_results(vec![]); }
    fn pick_place(&mut self, i: usize) {
        let Some(p) = self.places.get(i).cloned() else { return };
        self.toast(&format!("Weather set to {}", p.name));
        self.settings.place = Some(p);
        self.settings.save();
        self.go(Page::Settings);
        self.trail.clear();
        self.refresh_weather();
    }

    // ---- weather and clock ----------------------------------------------------------------

    fn refresh_weather(&mut self) {
        let Some(p) = self.settings.place.clone().filter(|_| self.online) else { return };
        let f = self.settings.fahrenheit;
        self.job(move || match weather::fetch(&p, f) {
            Ok((w, zone)) => ui(move |s| { s.weather = w; if s.settings.timezone.is_empty() { s.set_zone(zone); } s.show_weather(); }),
            Err(e) => { eprintln!("weather: {e}"); ui(|s| s.retry("weather")); }
        });
    }
    fn show_weather(&self) {
        let w = &self.weather;
        let days: Vec<Day> = w.days.iter().map(|d| Day { name: d.0.as_str().into(), icon: d.1.into(), high: format!("{}°", d.2).into(), low: format!("{}°", d.3).into() }).collect();
        let town = self.settings.place.as_ref().map(|p| p.name.split(',').next().unwrap_or("").to_string()).unwrap_or_default();
        self.on(|a| { a.set_temp(format!("{}°", w.temp).into()); a.set_sky(w.icon.into()); a.set_place(town.into()); a.set_days(ModelRc::new(VecModel::from(days))); });
    }
    fn set_zone(&mut self, z: String) {
        if jiff::tz::TimeZone::get(&z).is_ok() { self.settings.timezone = z; self.settings.save(); self.show_clock(); }
    }
    fn show_clock(&self) {
        let tz = jiff::tz::TimeZone::get(&self.settings.timezone).unwrap_or(jiff::tz::TimeZone::UTC);
        let now = jiff::Timestamp::now().to_zoned(tz);
        // no battery-backed clock: say nothing until the network has set the time
        let known = now.year() >= 2026 && !self.settings.timezone.is_empty();
        let t = if !known { String::new() } else if self.settings.clock_24h { now.strftime("%H:%M").to_string() } else { now.strftime("%-I:%M").to_string() };
        let d = if known { now.strftime("%A, %B %-d").to_string() } else { String::new() };
        self.on(|a| { if a.get_clock() != t.as_str() { a.set_clock(t.into()); } if a.get_date() != d.as_str() { a.set_date(d.into()); } });
    }

    /// The first seconds after a start often fail: the clock is not set yet, so no secure
    /// connection can be made. Trying again soon matters more than trying politely.
    fn retry(&mut self, what: &'static str) { self.again.entry(what).or_insert_with(|| Instant::now() + Duration::from_secs(8)); }

    /// Once a second.
    fn second(&mut self) {
        self.show_clock();
        if self.online {
            let due: Vec<&'static str> = self.again.iter().filter(|(_, t)| **t <= Instant::now()).map(|(k, _)| *k).collect();
            for k in due {
                self.again.remove(k);
                match k { "library" => self.refresh_library(), "weather" => self.refresh_weather(), "cover" => self.cover_again(), _ => self.want_lyrics() }
            }
        }
        if self.sleep.is_some_and(|s| s.0 <= Instant::now()) { self.sleep = None; if self.clock().playing { self.play_pause(); } }
        let idle = self.touched.elapsed();
        let playing = self.clock().playing;
        let Some((page, sheet, player)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open())) else { return };
        if page != Page::Setup && sheet == Sheet::None {
            if playing && !player && idle > Duration::from_secs(60) { self.on(|a| a.set_player_open(true)); }
            let m = self.settings.saver_minutes;
            if !playing && m > 0 && idle > Duration::from_secs(m as u64 * 60) { self.on(|a| a.set_sheet(Sheet::Saver)); }
        }
        if self.log_perf { let r = perf::take(); if r.frames > 0 { eprintln!("frames: {r:?}"); } }
        if self.settings.show_perf {
            let r = perf::take();
            let gpu = if r.software { format!("{}: SOFTWARE DRAWING, not the GPU", r.gpu) } else { r.gpu.clone() };
            self.on(|a| {
                a.set_perf_software(r.software);
                a.set_perf_a(format!("{gpu}   {:.0} fps   {} frames, {} late, worst {:.0} ms", r.fps, r.frames, r.late, r.worst_ms).into());
                a.set_perf_b(format!("draw {:.1} ms   knob to frame {:.0} ms   app memory {} MB", r.draw_ms, r.answer_ms, perf::memory_mb()).into());
            });
        }
        if self.confirm.as_ref().is_some_and(|c| c.1.elapsed() > Duration::from_secs(5)) { self.confirm = None; if page == Page::Settings { self.show_settings(); } }
    }
    fn light(&mut self) {
        let base = if self.settings.auto_brightness { device::Screen::light().map_or(device::chosen(self.settings.brightness), device::from_light) } else { device::chosen(self.settings.brightness) };
        let saver = self.on(|a| a.get_sheet() == Sheet::Saver).unwrap_or(false);
        self.screen.step(if saver { base * 0.45 } else { base });
    }

    // ---- setup ----------------------------------------------------------------------------

    fn step(&mut self, st: SetupStep) { self.on(|a| { a.set_step(st); a.set_page(Page::Setup); a.set_player_open(false); a.set_sheet(Sheet::None); }); }
    fn on_bt(&mut self, e: BtEvent) {
        let setup = self.page() == Page::Setup;
        match e {
            BtEvent::Confirm(name, code) => { self.on(|a| { a.set_pin(code.into()); a.set_pin_device(name.into()); }); self.touched = Instant::now(); self.step(SetupStep::Confirm); }
            BtEvent::PairingOver => if self.side.phone.is_some() && self.settings.setup_done { self.go(Page::Home); } else { self.setup_next(); },
            BtEvent::Phone(p) => { self.side.phone = p; if self.side.phone.is_none() { self.side.media = false; self.setup_next(); } else if setup { self.setup_next(); } self.show_playing(); }
            BtEvent::Tether(on) => self.set_online(on),
            BtEvent::TetherNote(n) => if setup || !self.online { self.on(|a| a.set_setup_note(n.into())); },
            BtEvent::MediaLink(on) => { self.side.media = on; if !on { let c = self.side.clock; self.side.clock.set(c.now(), c.length, false); } self.show_playing(); }
            BtEvent::Media(m) => self.on_media(m),
        }
    }
    pub fn set_online(&mut self, on: bool) {
        self.online = on;
        self.on(|a| a.set_online(on));
        if on {
            let _ = self.poll.send(());
            self.refresh_library();
            self.refresh_weather();
            self.want_lyrics();
        }
        if self.page() == Page::Setup { self.setup_next(); }
    }
    fn setup_next(&mut self) {
        if self.side.phone.is_none() {
            self.on(|a| a.set_setup_note("Ready to pair".into()));
            return self.step(SetupStep::Bluetooth);
        }
        if self.settings.setup_done { return if self.page() == Page::Setup && !self.linking() { self.go(Page::Home) }; }
        if !self.online { return self.step(SetupStep::Connecting); }
        self.begin_link();
    }
    fn linking(&self) -> bool { self.server.is_some() }

    pub fn begin_link(&mut self) {
        let Some(ip) = crate::net::tether_ip() else { return self.toast("Connect your phone's Bluetooth tethering first"); };
        let port: u16 = crate::net::base("THINGREVIVED_PORT", "80").parse().unwrap_or(80);
        let link = Link::read();
        let known = !link.client_id.is_empty();
        if self.server.is_none() {
            match Server::start(port, link, |e| ui(move |s| s.on_link(e))) { Ok(s) => self.server = Some(s), Err(e) => { eprintln!("link page: {e}"); return self.toast("Couldn't open the link page. Restart and try again."); } }
        }
        let url = if port == 80 { format!("http://{ip}/") } else { format!("http://{ip}:{port}/") };
        let shown = url.trim_start_matches("http://").trim_end_matches('/').to_string();
        self.on(|a| {
            a.set_qr(qr(&url)); a.set_setup_url(shown.into());
            a.set_setup_note(if known { "Your phone goes straight to Spotify." } else { "The first time, the page shows how to add your own free Spotify app ID." }.into());
        });
        self.step(SetupStep::Link);
    }
    fn on_link(&mut self, e: LinkEvent) {
        match e {
            LinkEvent::Working => self.step(SetupStep::Linking),
            LinkEvent::Zone(z) => { self.set_zone(z); }
            LinkEvent::Failed(m) => { self.on(|a| a.set_setup_note(m.into())); self.step(SetupStep::Link); }
            LinkEvent::Done(l, _) => {
                self.spotify.set_link(l);
                self.settings.setup_done = true;
                self.settings.save();
                self.sync_link();
                self.go(Page::Home);
                self.trail.clear();
                self.toast("Spotify is linked");
                let _ = self.poll.send(());
                self.refresh_library();
                // leave the page up long enough for the phone to send its time zone
                self.later("server", 8000, |s| s.server = None);
            }
        }
    }
    fn skip_link(&mut self) {
        if self.side.phone.is_none() { return; }
        self.server = None;
        self.settings.setup_done = true;
        self.settings.save();
        self.go(Page::Home);
        self.trail.clear();
    }
    fn sync_link(&mut self) {
        let l = self.linked();
        self.on(|a| a.set_linked(l));
        if !l { self.sp = Playback::default(); for t in &mut self.tabs { *t = Tab { epoch: t.epoch + 1, ..Default::default() }; } self.liked = Songs::new(&self.art, true, vec![], ""); self.liked_loaded = false; }
        self.shown_song.clear();
        self.show_home();
        self.show_playing();
    }
    fn confirm_pin(&mut self, yes: bool) { if let Some(b) = &self.bt { b.answer(yes); } self.on(|a| a.set_setup_note("Finishing the pairing".into())); if yes { self.step(SetupStep::Connecting); } }

    // ---- settings -------------------------------------------------------------------------

    fn show_settings(&mut self) {
        let st = &self.settings;
        let sure = |k: &str, v: String| if self.confirm.as_ref().is_some_and(|c| c.0 == k) { "Press again to confirm".to_string() } else { v };
        let row = |key: &str, title: &str, note: &str, value: String, kind: &str, on: bool| Setting { key: key.into(), title: title.into(), note: note.into(), value: value.into(), kind: kind.into(), on };
        let days = self.spotify.link().days_left();
        let v = vec![
            if self.linked() { row("unlink", "Spotify", &format!("Spotify asks you to approve again in {days} days"), sure("unlink", "Unlink".into()), "action", false) } else { row("link", "Spotify", "Playlists, albums, search and likes", "Link with a QR code".into(), "action", false) },
            row("phone", "Phone", self.side.phone.as_deref().unwrap_or("None paired"), sure("phone", "Forget and pair again".into()), "action", false),
            row("lyrics", "Lyric timing", "For every song. Set one song from its lyrics page.", offset_label(st.lyrics_ms), "step", false),
            row("town", "Weather", st.place.as_ref().map_or("Off", |p| p.name.as_str()), if st.place.is_some() { "Change".into() } else { "Choose a town".into() }, "action", false),
            row("unit", "Fahrenheit", "", String::new(), "switch", st.fahrenheit),
            row("24h", "24-hour clock", "", String::new(), "switch", st.clock_24h),
            row("zone", "Time zone", if st.timezone.is_empty() { "Set by linking Spotify or choosing a town" } else { "" }, st.timezone.rsplit('/').next().unwrap_or("").replace('_', " "), "step", false),
            row("auto", "Automatic brightness", "Uses the light sensor", String::new(), "switch", st.auto_brightness),
            row("bright", "Brightness", if st.auto_brightness { "Used when automatic is off" } else { "" }, format!("{}%", st.brightness), "step", false),
            row("sleep", "Sleep timer", &self.sleep.map_or("Pauses the music".to_string(), |s| format!("Pauses the music in {} min", s.0.saturating_duration_since(Instant::now()).as_secs() / 60 + 1)), self.sleep.map_or("Off".into(), |s| format!("{} min", s.1)), "step", false),
            row("saver", "Clock screen", "When nothing is playing", if st.saver_minutes == 0 { "Off".into() } else { format!("{} min", st.saver_minutes) }, "step", false),
            row("vstep", "Knob volume step", "", format!("{}", st.volume_step), "step", false),
            row("knob", "Reverse the knob", "", String::new(), "switch", st.knob_reversed),
            row("perf", "Frame rate readout", "Shows what the graphics chip is doing", String::new(), "switch", st.show_perf),
            row("test", "Frame rate test", "Ten seconds of page and player animation", "Run".into(), "action", false),
            row("ssh", "SSH over USB", st.ssh_note(), String::new(), "switch", st.ssh),
            row("flash", "Flashing mode", "Restarts ready for Terbium on a computer", sure("flash", "Restart to flash".into()), "action", false),
            row("restart", "Restart", "", sure("restart", "Restart".into()), "action", false),
            row("reset", "Erase and start over", "Removes your phone, Spotify link and settings", sure("reset", "Erase".into()), "action", false),
            row("about", NAME, "Free software, GPL 3. Not made by Spotify.", format!("Version {}", env!("CARGO_PKG_VERSION")), "info", false),
        ];
        self.on(|a| {
            let m = a.get_settings();
            // rows are updated in place so switches can animate
            match m.as_any().downcast_ref::<VecModel<Setting>>() { Some(old) if old.row_count() == v.len() => for (i, r) in v.into_iter().enumerate() { if old.row_data(i).as_ref() != Some(&r) { old.set_row_data(i, r); } }, _ => a.set_settings(ModelRc::new(VecModel::from(v))) }
        });
    }
    /// First press asks, second within five seconds does it.
    fn sure(&mut self, k: &str) -> bool {
        let yes = self.confirm.take().is_some_and(|c| c.0 == k);
        if !yes { self.confirm = Some((k.into(), Instant::now())); }
        yes
    }
    fn pick_setting(&mut self, i: usize, d: i32) {
        let Some(key) = self.on(|a| a.get_settings().row_data(i).map(|r| (r.key.to_string(), r.kind.to_string()))).flatten() else { return };
        self.on(|a| a.set_setting_sel(i as i32));
        // the knob press moves a stepped value forward
        let by = if d == 0 && key.1 == "step" { 1 } else { d };
        let s = &mut self.settings;
        match key.0.as_str() {
            "link" => return self.begin_link(),
            "unlink" => if self.sure("unlink") { self.spotify.unlink(); self.cache = Cache::default(); save("library.json", &self.cache); self.sync_link(); self.toast("Spotify is unlinked"); },
            "phone" => if self.sure("phone") { if let Some(b) = &self.bt { b.forget_all(); } self.side = BtSide::default(); self.settings.setup_done = self.linked(); self.settings.save(); return self.setup_next(); },
            "lyrics" => { s.lyrics_ms = (s.lyrics_ms + by * 100).clamp(-10_000, 10_000); self.show_offset(); }
            "town" => return self.begin_entry(),
            "unit" => { s.fahrenheit = !s.fahrenheit; self.refresh_weather(); }
            "24h" => s.clock_24h = !s.clock_24h,
            "zone" => { let at = ZONES.iter().position(|z| *z == s.timezone).map_or(0, |p| (p as i32 + by).rem_euclid(ZONES.len() as i32) as usize); s.timezone = ZONES[at].into(); }
            "auto" => s.auto_brightness = !s.auto_brightness,
            "bright" => { s.brightness = (s.brightness + by * 5).clamp(5, 100); s.auto_brightness = false; }
            "saver" => { let v = [0, 1, 2, 5, 10, 30]; let at = v.iter().position(|x| *x == s.saver_minutes).unwrap_or(3) as i32; s.saver_minutes = v[(at + by).clamp(0, 5) as usize]; }
            "sleep" => { let m = (self.sleep.map_or(0, |s| s.1) + by * 15).clamp(0, 120); self.sleep = (m > 0).then(|| (Instant::now() + Duration::from_secs(m as u64 * 60), m)); }
            "vstep" => s.volume_step = (s.volume_step + by).clamp(1, 10),
            "knob" => s.knob_reversed = !s.knob_reversed,
            "perf" => { s.show_perf = !s.show_perf; let on = s.show_perf; perf::take(); self.on(|a| a.set_perf_on(on)); }
            "test" => return self.frame_test(),
            "ssh" => {
                s.ssh = !s.ssh;
                let on = s.ssh;
                s.ssh_password.clear();
                std::thread::spawn(move || if let Some(p) = device::helper("ssh", &[if on { "on" } else { "off" }]) { ui(move |s| { s.settings.ssh_password = p; s.show_settings(); }) });
            }
            "flash" => if self.sure("flash") { device::helper("flash-mode", &[]); },
            "restart" => if self.sure("restart") { device::restart(); },
            "reset" => if self.sure("reset") { self.toast("Erasing"); device::helper("factory-reset", &[]); },
            _ => {}
        }
        self.settings.save();
        self.show_clock();
        self.show_settings();
    }

    /// Runs the same moves a person makes, and reports what the renderer measured.
    fn frame_test(&mut self) {
        self.on(|a| a.set_knob_mode(false));
        perf::take();
        let n = Rc::new(RefCell::new(0));
        let quiet = std::mem::replace(&mut self.settings.show_perf, false); // the readout would reset the counters
        self.on(|a| a.set_perf_on(false));
        self.timers.entry("test").or_default().start(TimerMode::Repeated, Duration::from_millis(500), move || with(|s| {
            let i = *n.borrow();
            *n.borrow_mut() += 1;
            match i {
                20.. => {
                    s.timers.remove("test");
                    let r = perf::take();
                    s.settings.show_perf = quiet;
                    s.on(|a| { a.set_perf_on(true); a.set_perf_software(r.software); });
                    s.on(|a| {
                        a.set_perf_a(format!("Test: {:.0} fps, {} frames, {} late, worst {:.0} ms", r.fps, r.frames, r.late, r.worst_ms).into());
                        a.set_perf_b(format!("draw {:.1} ms   {}", r.draw_ms, r.gpu).into());
                    });
                    eprintln!("frame test: {r:?}");
                    s.later("test-off", 12_000, move |s| { s.on(|a| a.set_perf_on(quiet)); });
                    s.go(Page::Settings);
                }
                i if i % 4 == 0 => { s.on(|a| a.set_player_open(true)); }
                i if i % 4 == 1 => { s.on(|a| a.set_lyrics_open(true)); }
                i if i % 4 == 2 => { s.on(|a| { a.set_lyrics_open(false); a.set_player_open(false); }); }
                i => { s.on(|a| a.set_page(if i % 8 == 3 { Page::Home } else { Page::Library })); }
            }
        }));
    }

    #[cfg(feature = "shots")]
    pub fn sim(&mut self, e: BtEvent) { self.on_bt(e) }
}

const ZONES: &[&str] = &[
    "America/New_York", "America/Chicago", "America/Denver", "America/Phoenix", "America/Los_Angeles", "America/Anchorage", "Pacific/Honolulu", "America/Halifax", "America/Sao_Paulo",
    "UTC", "Europe/London", "Europe/Paris", "Europe/Athens", "Africa/Lagos", "Africa/Johannesburg", "Asia/Dubai", "Asia/Karachi", "Asia/Kolkata", "Asia/Bangkok", "Asia/Shanghai", "Asia/Tokyo", "Australia/Sydney", "Pacific/Auckland",
];

fn qr(url: &str) -> Image {
    let q = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium).unwrap();
    // one pixel a module; the screen scales it up without smoothing
    let n = q.size();
    let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(n as u32, n as u32);
    for (i, p) in b.make_mut_slice().iter_mut().enumerate() { let v = if q.get_module(i as i32 % n, i as i32 / n) { 0 } else { 255 }; *p = Rgba8Pixel { r: v, g: v, b: v, a: 255 }; }
    Image::from_rgba8(b)
}

pub fn start(w: &MainWindow, bluetooth: bool) {
    let settings = Settings::load();
    let spotify = Spotify::new(Link::read());
    let art = Art::new();
    let (poll, polls) = channel::<()>();
    let pace = Arc::new(AtomicU64::new(4000));
    let polling = Arc::new(AtomicBool::new(false));

    {   // one thread asks Spotify what is playing, as often as `pace` says
        let (sp, pace) = (spotify.clone(), pace.clone());
        std::thread::Builder::new().name("poll".into()).spawn(move || loop {
            let _ = polls.recv_timeout(Duration::from_millis(pace.load(Ordering::Relaxed)));
            while polls.try_recv().is_ok() {}
            if !sp.linked() || crate::net::tether_ip().is_none() { std::thread::sleep(Duration::from_millis(500)); continue; }
            let t = Instant::now();
            let r = sp.now();
            let wait = if let Err(Error::Busy(s)) = &r { *s } else { 0 };
            ui(move |s| s.on_playback(r, t));
            std::thread::sleep(Duration::from_millis(300 + wait.min(120) * 1000)); // never faster than three a second
        }).unwrap();
    }

    let bt = bluetooth.then(|| {
        let (tx, rx) = channel();
        std::thread::Builder::new().name("bt-events".into()).spawn(move || for e in rx { ui(move |s| s.on_bt(e)); }).unwrap();
        Bt::start(NAME.into(), tx)
    });

    let app = App::get(w);
    let (linked, done) = (spotify.linked(), settings.setup_done);
    app.set_linked(linked);
    app.set_perf_on(settings.show_perf);
    app.set_page(if done { Page::Home } else { Page::Setup });
    app.set_setup_note("Starting Bluetooth".into());
    app.set_lyrics_note("Lyrics appear when your phone is playing".into());
    let state = State {
        window: w.as_weak(), spotify, settings, bt, pool: workers(3, "work"), orders: workers(1, "orders"), poll, pace, polling,
        side: BtSide::default(), sp: Playback::default(), sp_clock: Clock::default(), hold: None, shown_song: String::new(), shown_art: String::new(), online: false,
        cache: load("library.json"), heard: load("heard.json"), tabs: Default::default(), grid: Grid::new(&art, vec![]), liked: Songs::new(&art, true, vec![], ""), liked_next: None, liked_loaded: false,
        songs: Songs::new(&art, false, vec![], ""), queue: Songs::new(&art, true, vec![], ""), open: None, trail: vec![], generation: 0, results: vec![], places: vec![], entry: false, devices: vec![], waiting: None,
        lyrics: None, lyrics_key: String::new(), nudge: 0, server: None, confirm: None, held: None, top_down: None, touched: Instant::now(), sleep: None, log_perf: std::env::var_os("THINGREVIVED_LOG_FRAMES").is_some(), screen: device::Screen::default(), weather: Weather::default(), again: HashMap::new(), timers: HashMap::new(), art,
    };
    device::Screen::prepare();
    STATE.with(|s| *s.borrow_mut() = Some(state));
    wire(&app);
    with(|s| {
        s.show_home();
        s.show_clock();
        s.show_offset();
        let mut every = |name, ms, f: fn(&mut State)| s.timers.entry(name).or_default().start(TimerMode::Repeated, Duration::from_millis(ms), move || with(f));
        every("tick", 100, State::tick);
        every("second", 1000, State::second);
        every("light", 200, State::light);
        every("weather", 20 * 60_000, State::refresh_weather);
        every("library", 10 * 60_000, State::refresh_library);
    });
}

fn touch(f: impl FnOnce(&mut State)) { with(|s| { s.touched = Instant::now(); perf::input(); f(s) }) }

fn wire(a: &App) {
    a.on_go(|p| touch(|s| s.go(p)));
    a.on_open_card(|u| touch(|s| s.open_uri(&u)));
    a.on_play_pause(|| touch(State::play_pause));
    a.on_next(|| touch(|s| s.skip(true)));
    a.on_prev(|| touch(|s| s.skip(false)));
    a.on_toggle_shuffle(|| touch(|s| { let on = !s.on(|a| a.get_shuffle()).unwrap_or(false); s.set_modes(Some(on), None) }));
    a.on_cycle_repeat(|| touch(|s| { let m = match s.on(|a| a.get_repeat().to_string()).unwrap_or_default().as_str() { "off" => "context", "context" => "track", _ => "off" }; s.set_modes(None, Some(m)) }));
    a.on_toggle_like(|| touch(State::like));
    a.on_seek(|p| touch(|s| s.seek(p)));
    a.on_open_lyrics(|| touch(|s| { s.want_lyrics(); s.on(|a| a.set_lyrics_open(true)); s.tick(); }));
    a.on_open_sheet(|k| touch(|s| match k { Sheet::Devices => { s.waiting = None; s.choose_device(None) } Sheet::Queue => { s.on(|a| a.set_sheet(k)); s.look_ahead() } _ => { s.on(|a| a.set_sheet(k)); } }));
    a.on_back(|| touch(State::back));
    a.on_play_context(|sh| touch(|s| s.play_open(sh)));
    a.on_play_track(|i| touch(|s| s.play_track(i.max(0) as usize)));
    a.on_play_queue(|i| touch(|s| s.play_queue(i.max(0) as usize)));
    a.on_save_detail(|| touch(|s| {
        let on = !s.on(|a| a.get_detail_saved()).unwrap_or(false);
        s.on(|a| a.set_detail_saved(on));
        if let Some(u) = s.open.as_ref().map(|o| o.item.uri.clone()) { s.save_item(u, on); }
    }));
    a.on_pick_tab(|t| touch(|s| s.show_tab(t as usize)));
    a.on_near_end(|| with(|s| { let t = s.tab(); if t < 3 && s.tabs[t].loaded { s.load_tab(t) } }));
    a.on_tracks_near_end(|| with(|s| if s.page() == Page::Library { s.load_liked(false) } else { s.more_songs(false) }));
    a.on_pick_device(|d| touch(|s| s.pick_device(d.into())));
    a.on_pick_setting(|i, d| touch(|s| s.pick_setting(i as usize, d)));
    a.on_key(|k| touch(|s| s.key(&k)));
    a.on_nudge(|n| touch(|s| s.nudge(n)));
    a.on_save_sync(|all| touch(|s| s.save_sync(all)));
    a.on_seek_line(|i| touch(|s| {
        let Some(ms) = s.lyrics.as_ref().and_then(|l| l.lines.get(i as usize)).map(|l| (l.0 as i64 - s.offset() as i64).max(0)) else { return };
        if s.from_spotify() && s.sp_clock.length > 0 { let p = ms as f32 / s.sp_clock.length as f32; s.seek(p.min(1.0)); let c = s.side.clock; s.side.clock.set(ms as u32, c.length, c.playing); s.tick(); }
    }));
    a.on_confirm_pin(|y| touch(|s| s.confirm_pin(y)));
    a.on_show_bluetooth(|| touch(|s| { if let Some(b) = &s.bt { b.discoverable(true); } s.step(SetupStep::Bluetooth) }));
    a.on_skip_link(|| touch(State::skip_link));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_runs_and_stops() {
        let mut c = Clock::default();
        c.set(1000, 1200, true);
        std::thread::sleep(Duration::from_millis(60));
        assert!((1050..1200).contains(&c.now()));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(c.now(), 1200);
        c.set(500, 1200, false);
        assert_eq!(c.now(), 500);
    }
    #[test]
    fn zones_exist() { for z in ZONES { assert!(jiff::tz::TimeZone::get(z).is_ok(), "{z}"); } }
}
