//! The app: one state on the UI thread, worker threads for anything that can wait.
//!
//! Rule that keeps it smooth: nothing here blocks. Network, decoding and disk happen on workers,
//! which hand results back with `ui(..)`. Presses change the screen first and the phone second.
use crate::art::{self, Art, Turn, Want};
use crate::bt::{avrcp, hid, Bt, BtEvent};
use crate::device;
use crate::glide::Words;
use crate::input::Input;
use crate::lyrics::{self, Lyrics};
use crate::keys::{Do, Keys, Shift};
use crate::models::{self, card, clock, cover, px, want, Cards, Grid, Songs, CARD, SCALES, SMALL};
use crate::settings::{load, offset_label, save, Place, Preset, Settings};
use crate::spotify::{Device as Player, Error, Item, Paged, Playback, Res, Song, Spotify};
use crate::weather::{self, Weather};
use crate::{link, perf, touch as finger, update, App, Cap, Dot, Theme, Day, Device, Hour, MainWindow, Notice, Page, Setting, SetupStep, Sheet, Shelf};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use slint::{Color, ComponentHandle, Global, Image, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAME: &str = "ThingRevived";
const LIKED: &str = "thing:liked";
const LINK_CARD: &str = "thing:link";

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

/// Runs on the UI thread with the state. Safe to call from any thread.
pub fn ui(f: impl FnOnce(&mut State) + Send + 'static) { let _ = slint::invoke_from_event_loop(move || with(f)); }
/// The knob and the buttons.
pub fn input(i: Input) {
    let _ = slint::invoke_from_event_loop(move || {
        let w = STATE.with(|s| s.borrow().as_ref().and_then(|s| s.window.upgrade()));
        if let (Input::Knob(_), Some(w)) = (&i, w) { finger::halt(w.window()); }
        with(|s| s.input(i));
    });
}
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
struct BtSide { phone: Option<String>, song: avrcp::Song, clock: Clock, shuffle: Option<bool>, repeat: Option<u8>, liked: Option<bool>, queue: bool, media: bool,
    /// the phone app is there, whether its phone is online, and which player it tells about
    app: bool, app_online: bool, player: Option<Playing>, days: i64,
    /// changes with the picture that the player shows
    cover: i64 }
/// A player on the phone, which may be any app.
#[derive(Clone, Default)]
struct Playing { name: String, seek: bool, /// on another device
    away: bool }
/// The address of a page with songs like one: this, and then the song's.
const LIKE: &str = "like:";
/// The songs heard from playlists that Spotify made itself. It does not tell apps what is in them.
type Found = HashMap<String, Vec<Song>>;
/// A call that rings or runs.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Unread { key: String, from: String, app: String, title: String, text: String, at: i64 }
/// How long ago, in milliseconds, as short as it is said.
fn ago(ms: i64) -> String {
    match ms / 60_000 { m if m < 1 => "now".into(), m if m < 60 => format!("{m} min"), m if m < 24 * 60 => format!("{} hr", m / 60), m if m < 48 * 60 => "yesterday".into(), m => format!("{} days", m / 1440) }
}
struct Call { key: String, running: bool, since: Instant }

/// The last library seen, so the home page is full the moment the screen lights.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Cache { recent: Vec<Item>, playlists: Vec<Item>, albums: Vec<Item>, artists: Vec<Item>, top: Vec<Item> }

impl Cache {
    /// Every name in the library, for the words that a swipe on the keyboard may mean.
    fn names(&self) -> Vec<String> { [&self.recent, &self.playlists, &self.albums, &self.artists, &self.top].into_iter().flatten().flat_map(|i| [i.title.clone(), i.sub.clone()]).collect() }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Heard { title: String, artist: String, art: String }

#[derive(Default)]
struct Tab { items: Vec<Item>, next: Option<String>, loaded: bool, busy: bool, epoch: u64 }

/// `hidden` is a playlist whose songs Spotify does not list for apps. It shows what is playing instead.
struct Open { item: Item, next: Option<String>, busy: bool, hidden: bool }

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
    /// when Spotify on the phone last said something new of what it plays
    told: Option<Instant>,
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
    lyrics_busy: bool,
    /// the database answered that it has none
    lyrics_none: bool,
    lyrics_tries: u32,
    /// goes up with every song, so that lookups for the one before give up
    lyrics_turn: Arc<AtomicU32>,
    lyrics_work: Sender<Job>,
    keys: Keys,
    caps: Vec<Cap>,
    /// the key under the finger, and whether holding it has already done something
    typed: bool,
    /// where a finger has been on the keys, whether it glides, what words there are, what it may have meant,
    /// and the place and length of the word that was put in
    way: Vec<(f32, f32)>, gliding: bool, words: Option<Arc<Words>>, guesses: Vec<String>, last_word: Option<(usize, usize)>,
    /// where the next letter goes, and how wide the text is up to each
    cursor: usize, widths: Vec<f32>,
    /// the shelf that a finger moved last, and for each list the first row on screen and how many fit
    touched_shelf: Option<i32>, in_view: HashMap<String, (i32, i32)>,
    found: Found,
    /// rows for repairs are shown in Settings
    repairs: bool,
    show_perf: bool,
    update: update::State,

    call: Option<Call>,
    note: Option<String>,
    /// what waits on the phone, only as long as the phone is there, and the pictures of the apps it is from
    /// what Back goes to from a page about a playlist, an album or an artist, and whether the player was over it
    before: Vec<(Option<Item>, bool)>,
    /// songs that others like them were asked for, the list that was last started here song by song, and the
    /// names of what songs play from
    like: Vec<Song>, own: Option<(Item, Vec<String>)>, names: HashMap<String, String>,
    /// since when the phone says nothing of a song that plays, and when it was last told so
    silent: Option<(Instant, Option<Instant>)>,
    waiting_notes: Vec<Unread>, note_icons: HashMap<String, Option<Image>>, note_keys: Vec<String>, notes_known: bool,
    confirm: Option<(String, Instant)>,
    held: Option<(u8, Instant)>,
    top_down: Option<Instant>,
    touched: Instant,
    /// when the sleep timer pauses the music, and the minutes it was set to
    sleep: Option<(Instant, i32)>,
    log_perf: bool,
    /// the home page's items with the first one on screen, and the first shelf on screen
    shelves: Vec<(Vec<Item>, usize)>,
    top_shelf: usize,
    screen: device::Screen,
    weather: Weather,
    /// the knob is down on the player, where a short press and a long one differ
    pressed: bool,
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
        if p.context != self.sp.context && self.open.as_ref().is_some_and(|o| o.hidden) { self.later("hidden", 300, State::look_ahead); }
        let held = self.hold.is_some_and(|h| h > Instant::now());
        let same = self.sp.song.as_ref().map(|s| &s.uri) == p.song.as_ref().map(|s| &s.uri);
        if held && same {
            // our own press is newer than this answer
            self.sp.device = p.device;
            self.sp.context = p.context;
        } else if self.behind(&p) {
            // the phone's own player is newer than this answer too
            self.sp.device = p.device;
            self.later("behind", 700, |s| { let _ = s.poll.send(()); });
            return self.show_playing();
        } else {
            let lag = (asked.elapsed().as_millis() / 2) as u32;
            let len = p.song.as_ref().map_or(0, |s| s.ms);
            let fresh = p.progress + if p.playing { lag } else { 0 };
            // small differences are network noise; stepping back would make the bar twitch
            if !same || p.playing != self.sp_clock.playing || fresh.abs_diff(self.sp_clock.now()) > 700 { self.sp_clock.set(fresh, len, p.playing); }
            self.sp = p;
        }
        if !same { self.keep_found(); }
        // Spotify on the phone may be asleep while the music is on another device. Awake, it names the song,
        // which is what lyrics are looked up from.
        self.wake_phone();
        if let Some(d) = &self.sp.device { if !d.id.is_empty() && self.settings.last_device != d.id { self.settings.last_device = d.id.clone(); self.settings.save(); } }
        self.show_playing();
    }

    // ---- Spotify on this phone ------------------------------------------------------------
    // Its player tells at once what is done there. Spotify's service learns of it a moment later, and is only
    // asked now and then.

    fn phones_song(&self, s: &Song) -> bool {
        let (mine, plain) = (&self.side.song, |t: &str| crate::lyrics::plain_title(t).to_lowercase());
        // a title may be written in another way, but then the artist and the length fit
        !mine.title.is_empty() && (plain(&s.title) == plain(&mine.title) || (s.ms.abs_diff(mine.duration_ms) <= 1000 && s.artist.split(',').next().is_some_and(|a| !a.is_empty() && mine.artist.contains(a))))
    }
    /// Whether what it says is what plays: it plays here, or it is paused here and no other device plays.
    fn phone_knows(&self, device: Option<&Player>) -> bool {
        self.side.player.as_ref().is_some_and(|p| !p.away && p.name.starts_with("Spotify"))
            && (self.side.clock.playing || device.is_none_or(|d| matches!(d.kind.as_str(), "" | "Smartphone" | "Tablet")))
    }
    /// An answer of the service that doesn't have yet what was just done on the phone.
    fn behind(&self, p: &Playback) -> bool {
        self.told.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) && self.phone_knows(p.device.as_ref())
            && p.song.as_ref().is_none_or(|s| !self.phones_song(s) || p.playing != self.side.clock.playing || p.progress.abs_diff(self.side.clock.now()) > 3000)
    }
    fn follow_phone(&mut self) {
        // our own press comes first, and the phone may not have heard of it yet
        if let Some(left) = self.hold.and_then(|h| h.checked_duration_since(Instant::now())) { return self.later("follow", left.as_millis() as u64 + 30, Self::follow_phone); }
        if self.from_spotify() && self.phone_knows(self.sp.device.as_ref()) {
            // a skip there: the next song is known already
            if !self.sp.song.as_ref().is_some_and(|s| self.phones_song(s)) {
                let n = self.queue.items.borrow().iter().find(|s| s.uri.starts_with("spotify:") && self.phones_song(s)).cloned();
                if let Some(n) = n { self.preview(n); }
            }
            if self.sp.song.as_ref().is_some_and(|s| self.phones_song(s)) {
                let (c, len) = (self.side.clock, self.sp_clock.length);
                if c.playing != self.sp_clock.playing || c.now().abs_diff(self.sp_clock.now()) > 700 { self.sp_clock.set(c.now(), len, c.playing); }
                self.sp.playing = c.playing;
            }
            self.show_playing();
        }
        let _ = self.poll.send(());
    }

    fn wake_phone(&mut self) {
        let mine = &self.side.song;
        let other = self.sp.song.as_ref().is_some_and(|s| crate::lyrics::plain_title(&s.title).to_lowercase() != crate::lyrics::plain_title(&mine.title).to_lowercase() && s.ms.abs_diff(mine.duration_ms) > 3000);
        // it may also still be at the song that it played last itself
        let asleep = self.sp.playing && self.side.app && (mine.title.is_empty() || (!self.side.clock.playing && other));
        if !asleep { self.silent = None; return; }
        let empty = mine.title.is_empty();
        let (since, told) = *self.silent.get_or_insert((Instant::now(), None));
        // a new song may reach the phone a moment later
        if since.elapsed() < Duration::from_secs(4) { return self.later("silent", 4100, Self::wake_phone); }
        if told.is_none() { self.on(|a| a.set_lyrics_note("Waiting for Spotify on your phone".into())); }
        if let Some(t) = told.filter(|t| t.elapsed() < Duration::from_secs(60)) {
            if t.elapsed() > Duration::from_secs(14) && empty { self.on(|a| a.set_lyrics_note("No lyrics, because Spotify on your phone doesn't name this song. Try opening it there.".into())); }
            return;
        }
        self.silent = Some((since, Some(Instant::now())));
        if !empty { self.side.player = None; self.side.song = avrcp::Song::default(); self.want_lyrics(); self.on(|a| a.set_lyrics_note("Waiting for Spotify on your phone".into())); }
        let on = self.sp.device.as_ref().map(|d| d.kind.clone()).unwrap_or_default();
        self.tell_phone(json!({ "news": "silent", "on": on }));
        self.later("silent", 15_000, Self::wake_phone);
    }
    fn tell_phone(&self, what: Value) { if let Some(l) = link::current() { self.job(move || l.tell(what)); } }
    /// For the report that the phone app can show. No names in here.
    fn diary(&self, text: &str) { self.tell_phone(json!({ "news": "diary", "text": text })); }

    /// Adds the song to what is known of a playlist that Spotify keeps to itself.
    fn keep_found(&mut self) {
        let of = &self.sp.context;
        if !of.starts_with("spotify:playlist:") || !(of.starts_with("spotify:playlist:37i9dQZ") || self.found.contains_key(of)) { return; }
        let Some(song) = self.sp.song.clone() else { return };
        let l = self.found.entry(of.clone()).or_default();
        if l.iter().any(|s| s.uri == song.uri) { return; }
        l.insert(0, song);
        l.truncate(100);
        if self.found.len() > 40 { if let Some(k) = self.found.keys().find(|k| **k != self.sp.context).cloned() { self.found.remove(&k); } }
        save("found.json", &self.found);
    }

    fn on_media(&mut self, e: avrcp::Event) {
        if self.side.player.is_some() { return; } // the phone app knows the same and more, and sooner
        self.on_player(e);
    }
    fn on_player(&mut self, e: avrcp::Event) {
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
                if let Some(on) = self.side.liked { a.set_liked(on); }
                a.set_shuffle(self.side.shuffle.unwrap_or(false));
                a.set_repeat(match self.side.repeat { Some(2) => "track", Some(3 | 4) => "context", _ => "off" }.into());
                a.set_device_name(self.side.player.as_ref().map(|p| p.name.clone()).filter(|n| !n.is_empty()).or(self.side.phone.clone()).unwrap_or_default().into()); a.set_device_kind("Smartphone".into());
            }
            a.set_seekable(sp || self.side.player.as_ref().is_some_and(|p| p.seek));
            a.set_can_like(sp || self.side.liked.is_some());
            a.set_can_queue(sp || self.side.queue);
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
        self.show_source();
        self.tick();
    }

    /// Bluetooth gives no picture, so it is looked up by name. The song is often known before the
    /// internet is.
    fn want_cover(&mut self, title: String, artist: String, album: String) {
        if !self.online { return self.retry("cover"); }
        let key = self.shown_song.clone();
        let sp = self.linked().then(|| self.spotify.clone());
        self.job(move || {
            // Spotify itself, if it is linked, by the names that the phone gives
            let by = artist.split([',', ';']).next().unwrap_or("").trim().to_lowercase();
            let same = |t: &str| crate::lyrics::plain_title(t).to_lowercase();
            let r = art::find_cover(&title, &artist, &album, || sp.as_ref()?.search(&format!("{title} {by}")).ok()?.into_iter()
                .find(|i| i.kind() == "track" && same(&i.title) == same(&title) && i.sub.to_lowercase().contains(&by)).map(|i| i.art));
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
        if !self.from_spotify() {
            let Some(l) = link::current().filter(|_| self.side.queue) else { return };
            return self.job(move || if let Ok(mut m) = l.ask("player.queue", json!({}), 8) {
                let q = m.head["value"].as_array_mut().map(std::mem::take).unwrap_or_default();
                let q = q.iter().map(|x| Song { uri: format!("queue:{}", x["id"]), title: x["title"].as_str().unwrap_or("").into(), artist: x["artist"].as_str().unwrap_or("").into(), ..Default::default() }).collect();
                ui(move |s| s.set_queue(q));
            });
        }
        self.ask(|s| s.queue(), |s, r| if let Ok(q) = r {
            for n in q.iter().take(2) { for size in [px(cover()), px(SMALL)] { s.art.load(Want { url: n.art.clone(), size, round: false }, Turn::Now, |_| {}); } }
            s.set_queue(q);
        });
    }
    /// Setting a whole song's lines takes as long as a few pictures. Unless they are waited for, that is left
    /// for a moment when nothing moves.
    fn show_lines(&mut self, lines: Vec<slint::SharedString>, synced: bool, tries: u32) {
        let moving = self.window.upgrade().is_some_and(|w| w.window().has_active_animations());
        if moving && tries < 15 && self.on(|a| a.get_lyrics_open()) != Some(true) {
            let key = self.lyrics_key.clone();
            return self.later("lines", 150, move |s| if s.lyrics_key == key { s.show_lines(lines, synced, tries + 1) });
        }
        self.on(|a| { a.set_lyrics_synced(synced); a.set_line_count(lines.len() as i32); a.set_lines(ModelRc::new(VecModel::from(lines))); });
        self.tick();
    }
    fn set_queue(&mut self, q: Vec<Song>) {
        self.queue = Songs::new(&self.art, true, q, "");
        let m = self.queue.clone();
        self.on(|a| { a.set_queue_count(m.row_count() as i32); a.set_queue(ModelRc::from(m)); a.set_queue_sel(0); });
        self.show_hidden();
    }

    fn show_cover(&mut self, url: String) {
        if url == self.shown_art && !url.is_empty() { return; }
        self.shown_art = url.clone();
        if url.is_empty() { self.on(|a| { a.set_has_cover(false); a.set_tint(Color::from_rgb_u8(38, 48, 44)); }); return; }
        let big = Want { url: url.clone(), size: px(cover()), round: false };
        let small = Want { url: url.clone(), size: px(SMALL), round: false };
        if let (Some(b), Some(s)) = (self.art.cached(&big), self.art.cached(&small)) { self.put_cover(b, s); return; }
        // the old cover stays up while the new one is on its way, but not for long
        let u = url.clone();
        self.later("cover", 1200, move |s| if s.shown_art == u { s.on(|a| a.set_has_cover(false)); });
        let art = self.art.clone();
        self.art.load(big, Turn::Now, move |b| art.load(small, Turn::Now, move |sm| ui(move |s| if s.shown_art == url && b.width() == px(cover()) { s.timers.remove("cover"); s.put_cover(b, sm); })));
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
            // the bar is some 400 pixels wide: smaller steps would redraw the screen for nothing
            if (p - a.get_progress()).abs() * 400.0 >= 1.0 { a.set_progress(p); }
            let e = clock(ms);
            if a.get_elapsed() != e.as_str() {
                a.set_elapsed(e.into());
                a.set_remaining(if c.length > 0 { format!("-{}", clock(c.length - ms.min(c.length))).into() } else { Default::default() });
            }
            if a.get_lyrics_open() {
                if let Some(l) = self.lyrics.as_ref().filter(|l| l.synced) {
                    let i = lyrics::line_at(&l.lines, self.side.clock.now() as i64 + self.settings.lyrics_ms as i64);
                    if i != a.get_line() { a.set_line(i); }
                }
            }
        });
        let left = c.length.saturating_sub(ms) as u64;
        // the phone tells of what is done on it, but not of what is done on another device
        let slow = if self.side.media && !self.side.song.title.is_empty() && self.phone_knows(self.sp.device.as_ref()) { 15_000 } else { 4_000 };
        self.pace.store(if c.playing { slow.min(left + 350) } else { slow * 2 }, Ordering::Relaxed);
    }

    // ---- lyrics ---------------------------------------------------------------------------

    /// Looked up from the phone's own song details only; see `lyrics.rs` for why.
    fn want_lyrics(&mut self) {
        let song = self.side.song.clone();
        let key = lyrics::key(&song);
        if key != self.lyrics_key {
            self.lyrics_key = key.clone();
            self.lyrics = None;
            self.lyrics_tries = 0;
            (self.lyrics_busy, self.lyrics_none) = (false, false);
            self.lyrics_turn.fetch_add(1, Ordering::Relaxed);
            self.again.remove("lyrics");
            // the lines of the song before go at once, whatever comes next
            self.on(|a| {
                a.set_lines(Default::default()); a.set_line_count(0); a.set_line(-1); a.set_lyrics_synced(false);
                a.set_lyrics_title(song.title.as_str().into()); a.set_lyrics_artist(song.artist.as_str().into());
                a.set_lyrics_note(if song.title.is_empty() { "Lyrics appear when your phone is playing" } else { "Looking for lyrics" }.into());
            });
        }
        if self.lyrics.is_some() || self.lyrics_busy || self.lyrics_none || song.title.is_empty() || !self.online { return; }
        self.lyrics_busy = true;
        let (turn, mine) = (self.lyrics_turn.clone(), self.lyrics_turn.load(Ordering::Relaxed));
        let _ = self.lyrics_work.send(Box::new(move || {
            let r = lyrics::fetch(&song, &|| turn.load(Ordering::Relaxed) == mine);
            ui(move |s| {
                if s.lyrics_key != key { return; }
                s.lyrics_busy = false;
                match r {
                    Ok(Some(l)) => {
                        let lines: Vec<slint::SharedString> = l.lines.iter().map(|x| x.1.as_str().into()).collect();
                        let synced = l.synced;
                        s.lyrics = Some(l);
                        s.diary(if synced { "lyrics with times" } else { "lyrics without times" });
                        s.show_lines(lines, synced, 0);
                    }
                    Ok(None) => { s.lyrics_none = true; s.diary("no lyrics for the song"); s.on(|a| a.set_lyrics_note("No lyrics for this song".into())); }
                    Err(e) => {
                        // asked again after 1, 2 and 4 seconds before saying anything, then every half minute
                        eprintln!("lyrics: {e}");
                        s.diary("the lyrics service did not answer");
                        s.lyrics_tries += 1;
                        let wait = if s.lyrics_tries < 4 { 1 << (s.lyrics_tries - 1) } else { 30 };
                        s.again.insert("lyrics", Instant::now() + Duration::from_secs(wait));
                        if s.lyrics_tries >= 4 { s.on(|a| a.set_lyrics_note("The lyrics service isn't answering. Trying again soon.".into())); }
                    }
                }
            });
        }));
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
            self.pressed(on, self.side.clock.now());
            self.order(move |s| if on { s.resume() } else { s.pause() });
        } else if self.linked() && self.side.song.title.is_empty() {
            self.play(json!({})); // nothing anywhere: carry on where Spotify left off
        } else if self.tell_player(json!({ "do": if on { "play" } else { "pause" } })) {
            let c = self.side.clock;
            self.side.clock.set(c.now(), c.length, on);
        } else if self.remote(hid::Key::PlayPause) {
            let c = self.side.clock;
            self.side.clock.set(c.now(), c.length, on);
            if let Some(b) = &self.bt { b.media(avrcp::Command::Expect { playing: on }); }
        } else { self.no_phone(); }
        self.show_playing();
    }
    /// For a player that is not Spotify, when the phone app is there.
    fn tell_player(&self, mut what: Value) -> bool {
        let Some(l) = link::current().filter(|_| self.side.player.is_some()) else { return false };
        what["news"] = "player".into();
        self.job(move || l.tell(what));
        true
    }
    fn no_phone(&mut self) { self.toast(if self.side.phone.is_some() { "Your phone isn't connected" } else { "Pair a phone in Settings" }); }
    fn skip(&mut self, forward: bool) {
        if self.from_spotify() {
            if !forward && self.sp_clock.now() > 3000 { return self.seek(0.0); }
            if forward { let n = self.queue.items.borrow().first().cloned(); if let Some(n) = n { self.preview(n); } self.show_playing(); }
            self.order(move |s| if forward { s.next() } else { s.previous() });
        } else if self.tell_player(json!({ "do": if forward { "next" } else { "previous" } })) {
        } else if !self.remote(if forward { hid::Key::Next } else { hid::Key::Previous }) { self.no_phone(); }
    }
    /// Shows a song before Spotify confirms it, so a press answers in one frame.
    fn preview(&mut self, n: Song) {
        self.sp_clock.set(0, n.ms, true);
        self.sp.song = Some(n);
        self.sp.playing = true;
    }
    fn seek(&mut self, to: f32) {
        if !self.from_spotify() {
            let c = self.side.clock;
            if c.length == 0 || !self.side.player.as_ref().is_some_and(|p| p.seek) { return; }
            let ms = (c.length as f32 * to) as u32;
            if self.tell_player(json!({ "do": "seek", "ms": ms })) { self.side.clock.set(ms, c.length, c.playing); self.tick(); }
            return;
        }
        let len = self.sp_clock.length;
        let ms = (len as f32 * to) as u32;
        let playing = self.sp_clock.playing;
        self.sp_clock.set(ms, len, playing);
        self.pressed(self.side.clock.playing, ms);
        self.tick();
        self.order(move |s| s.seek(ms));
    }
    /// The phone cannot see what was pressed here for a song on another device, so it is told, and the lyrics
    /// follow at once.
    fn pressed(&mut self, on: bool, ms: u32) {
        if !self.side.player.as_ref().is_some_and(|p| p.away) { return; }
        let len = self.side.clock.length;
        self.side.clock.set(ms, len, on);
        self.tell_player(json!({ "do": "elsewhere", "on": on, "ms": ms }));
    }
    fn set_modes(&mut self, shuffle: Option<bool>, repeat: Option<&'static str>) {
        if self.from_spotify() {
            if let Some(on) = shuffle { self.sp.shuffle = on; self.order(move |s| s.shuffle(on)); }
            if let Some(m) = repeat { self.sp.repeat = m.into(); self.order(move |s| s.repeat(m)); }
        } else if self.side.player.is_some() && (self.side.shuffle.is_some() || self.side.repeat.is_some()) {
            if let Some(on) = shuffle { self.side.shuffle = Some(on); self.tell_player(json!({ "do": "shuffle", "on": on })); }
            if let Some(m) = repeat { self.side.repeat = Some(match m { "track" => 2, "context" => 3, _ => 1 }); self.tell_player(json!({ "do": "repeat", "mode": m })); }
        } else if let (Some(b), true) = (&self.bt, self.side.shuffle.is_some() || self.side.repeat.is_some()) {
            if let Some(on) = shuffle { self.side.shuffle = Some(on); b.media(avrcp::Command::Set { attr: avrcp::SETTING_SHUFFLE, value: if on { 2 } else { 1 } }); }
            if let Some(m) = repeat { let v = match m { "track" => 2, "context" => 3, _ => 1 }; self.side.repeat = Some(v); b.media(avrcp::Command::Set { attr: avrcp::SETTING_REPEAT, value: v }); }
        } else { self.toast("Your phone doesn't offer that over Bluetooth"); }
        self.show_playing();
    }
    fn like(&mut self) {
        let on = !self.on(|a| a.get_liked()).unwrap_or(false);
        if !self.from_spotify() {
            if self.side.liked.is_none() { return self.toast("This player can't like songs from here"); }
            self.side.liked = Some(on);
            self.tell_player(json!({ "do": "like", "on": on }));
            return self.show_playing();
        }
        let Some(song) = self.sp.song.clone() else { return };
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
        let by = steps * 4;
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
        if !self.linked() { return self.toast("Link Spotify in the phone app to start music here"); }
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
    /// The line above the song's name: the playlist, album or artist that it plays from.
    fn show_source(&mut self) {
        let sp = self.from_spotify();
        let song = self.sp.song.clone().filter(|_| sp).unwrap_or_default();
        let (text, open) = match if sp { self.source_of(&song) } else { None } {
            Some(i) if i.kind() == "album" => (String::new(), true),
            Some(i) => (format!("From {}", i.title), true),
            None if sp => (String::new(), !song.album_uri.is_empty()),
            None => (String::new(), false),
        };
        self.on(|a| { if a.get_source() != text.as_str() { a.set_source(text.into()); } a.set_source_open(open); });
    }
    fn source_of(&mut self, song: &Song) -> Option<Item> {
        let uri = self.sp.context.clone();
        let is = |uri: &str, title: &str| Some(Item { uri: uri.into(), title: title.into(), ..Default::default() });
        if uri.ends_with(":collection") { return is(LIKED, "Liked Songs"); }
        if uri.is_empty() { return self.own.as_ref().filter(|o| o.1.contains(&song.uri)).map(|o| { let mut i = o.0.clone(); if i.uri.starts_with(LIKE) { i.title = format!("songs like {}", i.title); } i }); }
        let kind = uri.split(':').nth(1).unwrap_or("").to_string();
        if kind == "album" { return Some(Item { uri, title: song.album.clone(), sub: song.artist.clone(), art: song.art.clone(), art_small: song.art_small.clone() }); }
        if !matches!(kind.as_str(), "playlist" | "artist") { return None; }
        if let Some(i) = self.find(&uri) { return Some(i); }
        if let Some(i) = song.artists.iter().find(|a| a.uri == uri) { return is(&uri, &i.title); }
        if let Some(n) = self.names.get(&uri) { return if n.is_empty() { None } else { is(&uri, n) }; }
        if self.names.len() > 60 { self.names.clear(); }
        self.names.insert(uri.clone(), String::new());
        self.ask({ let u = uri.clone(); move |s| s.open(&u) }, move |s, r| {
            match r {
                Ok(i) => { s.names.insert(uri, i.title); }
                // Spotify names its own playlists to nobody
                Err(Error::Missing | Error::Forbidden) => { s.names.insert(uri, "a playlist by Spotify".into()); }
                // asked again with the next news of what plays
                Err(_) => { s.names.remove(&uri); return; }
            }
            s.show_source();
        });
        None
    }
    fn open_source(&mut self) {
        let Some(song) = self.sp.song.clone().filter(|_| self.from_spotify()) else { return };
        match self.source_of(&song) {
            Some(i) if i.uri == LIKED => self.open_uri(LIKED),
            Some(mut i) => {
                if let Some(o) = self.own.as_ref().filter(|o| o.0.uri == i.uri) { i = o.0.clone(); }
                if i.title == "a playlist by Spotify" { i.title = "Made by Spotify".into(); }
                self.open_item(i)
            }
            None if !song.album_uri.is_empty() => self.open_item(Item { uri: song.album_uri, title: song.album, sub: song.artist, art: song.art, art_small: song.art_small }),
            None => {}
        }
    }
    fn open_artist(&mut self) {
        let who = self.sp.song.as_ref().filter(|_| self.from_spotify()).map(|s| s.artists.clone()).unwrap_or_default();
        match who.len() {
            0 => self.toast("Spotify doesn't say who this is yet"),
            1 => self.pick_person(0),
            _ => { self.on(|a| { a.set_people(ModelRc::new(VecModel::from(who.iter().map(|w| w.title.as_str().into()).collect::<Vec<slint::SharedString>>()))); a.set_people_sel(0); a.set_sheet(Sheet::People); }); }
        }
    }
    fn pick_person(&mut self, i: usize) {
        let Some(w) = self.sp.song.as_ref().and_then(|s| s.artists.get(i).cloned()) else { return };
        self.on(|a| a.set_sheet(Sheet::None));
        let i = self.find(&w.uri).unwrap_or(Item { uri: w.uri, title: w.title, sub: "Artist".into(), ..Default::default() });
        self.open_item(i);
    }
    fn open_radio(&mut self) {
        let Some(song) = self.sp.song.clone().filter(|s| self.from_spotify() && !s.artists.is_empty()) else { return self.toast("Spotify doesn't say who this is yet") };
        let i = Item { uri: format!("{LIKE}{}", song.uri), title: song.title.clone(), sub: "From its artists and your playlists".into(), art: song.art.clone(), art_small: song.art_small.clone() };
        self.like.retain(|s| s.uri != song.uri);
        self.like.insert(0, song);
        self.like.truncate(16);
        self.open_item(i);
    }
    fn play_open(&mut self, shuffle: bool) {
        let uri = if let Some(o) = &self.open { o.item.uri.clone() } else { return };
        let was = self.sp.shuffle;
        let fallback = self.settings.last_device.clone();
        let mut body = json!({"context_uri": uri});
        if uri.starts_with(LIKE) {
            let l: Vec<String> = self.songs.items.borrow().iter().map(|s| s.uri.clone()).collect();
            if l.is_empty() { return; }
            body = json!({ "uris": l });
            self.own = self.open.as_ref().map(|o| (o.item.clone(), l));
        }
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
        if self.open.as_ref().is_some_and(|o| o.hidden) {
            if self.sp.context == self.open.as_ref().unwrap().item.uri && i <= self.queue.row_count().min(20) { return if i == 0 { self.on(|a| a.set_player_open(true)); } else { self.play_queue(i - 1) }; }
        }
        let Some(item) = self.open.as_ref().map(|o| o.item.clone()) else { return };
        if matches!(item.kind(), "album" | "playlist") { return self.play_song(l, i, Some(item.uri)); }
        // Spotify starts an artist or a list made here only as single songs. The records in it are not songs
        let i = l[..i].iter().filter(|s| s.uri.starts_with("spotify:track:")).count();
        let l: Vec<Song> = l.into_iter().filter(|s| s.uri.starts_with("spotify:track:")).collect();
        self.own = Some((item, l.iter().map(|s| s.uri.clone()).collect()));
        self.play_song(l, i, None);
    }
    fn play_queue(&mut self, i: usize) {
        let l = self.queue.items.borrow().clone();
        let Some(n) = l.get(i).cloned() else { return };
        if let Some(id) = n.uri.strip_prefix("queue:").and_then(|x| x.parse::<i64>().ok()) { self.tell_player(json!({ "do": "queue", "id": id })); self.on(|a| a.set_sheet(Sheet::None)); return; }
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
            v.truncate(12);
            v.push(Item { uri: LINK_CARD.into(), title: "Link Spotify".into(), sub: "If you want its library".into(), ..Default::default() });
            shelves.push(("Played lately", v));
        }
        self.shelves = shelves.iter().map(|(_, i)| (i.clone(), 0)).collect();
        self.look();
        let v: Vec<Shelf> = shelves.into_iter().map(|(t, i)| Shelf { title: t.into(), cards: ModelRc::from(Cards::new(&self.art, CARD, i)) }).collect();
        self.on(|a| {
            // the knob stays on a card that is still there
            let s = a.get_home_shelf().clamp(0, (v.len() as i32 - 1).max(0));
            let n = v.get(s as usize).map_or(0, |s| s.cards.row_count() as i32);
            a.set_home_shelf(s); a.set_home_card(a.get_home_card().clamp(0, (n - 1).max(0)));
            a.set_shelves(ModelRc::new(VecModel::from(v)));
        });
        self.settle();
    }
    /// Has what the knob is on brought into view again, once what is new has been laid out.
    fn settle(&mut self) {
        if self.on(|a| a.get_knob_mode()) != Some(true) { return; }
        self.later("settle", 40, |s| { s.on(|a| a.set_turns(a.get_turns() + 1)); });
    }

    /// Tells the cover loader what the home page is showing, so those come first.
    fn look(&self) {
        let seen = self.shelves.iter().skip(self.top_shelf).take(3).flat_map(|(v, first)| v.iter().skip(*first).take(5)).map(|i| want(i, CARD)).collect();
        self.art.look(seen);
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
        let empty = if self.linked() { ["No playlists yet", "No saved albums yet", "You don't follow any artists yet"][t] } else { "Link Spotify in the phone app to see your library here" };
        self.on(|a| { a.set_grid(ModelRc::from(g)); a.set_grid_count(n); a.set_grid_sel(0); a.set_grid_loading(loading); a.set_grid_empty(empty.into()); });
        self.settle();
        if loading { self.load_tab(t); }
    }
    fn show_liked(&self) {
        let m = self.liked.clone();
        let (loading, linked) = (!self.liked_loaded, self.linked());
        self.on(|a| {
            a.set_track_count(m.row_count() as i32); a.set_tracks(ModelRc::from(m)); a.set_track_sel(0); a.set_tracks_loading(loading && linked);
            a.set_tracks_note(if linked { "Songs you like will show here" } else { "Link Spotify in the phone app to see your liked songs" }.into());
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
        if uri.starts_with("heard:") { return self.toast("Link Spotify in the phone app to play this from here"); }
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

    /// Opens it, and remembers what Back goes to: the page before, the item before, or the player.
    fn open_item(&mut self, i: Item) {
        let inside = self.page() == Page::Detail;
        if !inside { self.before.clear(); }
        let old = self.open.as_ref().filter(|_| inside).map(|o| o.item.clone());
        let player = self.on(|a| a.get_player_open()) == Some(true);
        if self.before.len() > 12 { self.before.remove(0); }
        self.before.push((old, player));
        self.show_item(i);
    }
    fn show_item(&mut self, i: Item) {
        let kind = i.kind().to_string();
        let like = i.uri.starts_with(LIKE);
        let artist = kind == "artist";
        self.songs = Songs::new(&self.art, kind != "album", vec![], "");
        let m = self.songs.clone();
        let w = Want { url: i.art.clone(), size: px(CARD), round: artist };
        let now = self.art.cached(&w);
        self.on(|a| {
            { let mut d = card(&i, now.clone().map(Image::from_rgba8)); if artist { d.sub = "Songs and albums".into(); } a.set_detail(d); }
            if let Some(p) = &now { a.set_detail_art(Image::from_rgba8(p.clone())); let (r, g, b) = art::tint(p); a.set_detail_tint(Color::from_rgb_u8(r, g, b)); } else { a.set_detail_tint(Color::from_rgb_u8(38, 48, 44)); }
            a.set_detail_kind(match kind.as_str() { "album" => "Album", "artist" => "Artist", _ if like => "Songs like", _ => "Playlist" }.into()); a.set_detail_can_save(!like);
            a.set_tracks(ModelRc::from(m)); a.set_track_count(0); a.set_track_sel(-3); a.set_tracks_art(kind != "album");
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
        if i.art.is_empty() && !like {
            // opened by its name alone, from the player
            let u = uri.clone();
            self.ask(move |s| s.open(&u), move |s, r| if let Ok(i) = r { if s.open.as_ref().is_some_and(|o| o.item.uri == i.uri && o.item.art.is_empty()) { s.fill_item(i); } });
        }
        self.open = Some(Open { item: i, next: None, busy: false, hidden: false });
        self.on(|a| a.set_player_open(false));
        self.go(Page::Detail);
        self.more_songs(true);
        if like { return; }
        let u = uri.clone();
        self.ask(move |s| s.saved(&u), move |s, r| if let Ok(on) = r { if s.open.as_ref().is_some_and(|o| o.item.uri == uri) { s.on(|a| a.set_detail_saved(on)); } });
    }
    fn fill_item(&mut self, i: Item) {
        let w = Want { url: i.art.clone(), size: px(CARD), round: i.kind() == "artist" };
        let uri = i.uri.clone();
        let playlist = i.kind() == "playlist";
        self.on(|a| { let mut d = a.get_detail(); d.title = i.title.as_str().into(); if playlist && !i.sub.is_empty() { d.sub = i.sub.as_str().into(); } a.set_detail(d); });
        if let Some(o) = self.open.as_mut() { o.item = i; }
        self.art.load(w, Turn::Now, move |p| ui(move |s| if s.open.as_ref().is_some_and(|o| o.item.uri == uri) {
            let (r, g, b) = art::tint(&p);
            s.on(|a| { let mut d = a.get_detail(); d.has_art = true; a.set_detail(d); a.set_detail_art(Image::from_rgba8(p)); a.set_detail_tint(Color::from_rgb_u8(r, g, b)); });
        }));
    }
    fn more_songs(&mut self, first: bool) {
        let Some(o) = self.open.as_mut() else { return };
        if o.busy || (!first && o.next.is_none()) { return; }
        o.busy = true;
        let (item, next) = (o.item.clone(), o.next.clone());
        let uri = item.uri.clone();
        let seed = self.like.iter().find(|s| s.uri == uri[..].strip_prefix(LIKE).unwrap_or("-")).cloned();
        self.ask(move |s| {
            if let Some(song) = seed { return Ok(Paged { items: s.like(&song)?, next: None }); }
            if item.kind() == "artist" {
                // some songs first, then the records
                let mut songs = s.artist_songs(&item.uri, &item.title).unwrap_or_default();
                songs.extend(s.artist_albums(item.id())?.into_iter().map(|a| Song { uri: a.uri, title: a.title, artist: "Album".into(), art: a.art, art_small: a.art_small, ..Default::default() }));
                return Ok(Paged { items: songs, next: None });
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
                Err(Error::Missing | Error::Forbidden) if first && uri.starts_with("spotify:playlist:") => {
                    if let Some(o) = s.open.as_mut() { o.hidden = true; }
                    s.on(|a| a.set_tracks_loading(false));
                    s.show_hidden();
                    s.look_ahead();
                }
                Err(e) => { s.on(|a| { a.set_tracks_loading(false); a.set_tracks_note(e.to_string().into()); }); }
            }
        });
    }
    /// Spotify lists the songs of a playlist only if a person made it. The rest still play, and while one
    /// does, its page shows the song and what comes next.
    fn show_hidden(&mut self) {
        let Some(o) = self.open.as_ref().filter(|o| o.hidden) else { return };
        let playing = self.sp.context == o.item.uri;
        let mut v: Vec<Song> = if playing { self.sp.song.iter().cloned().chain(self.queue.items.borrow().iter().cloned()).take(21).collect() } else { vec![] };
        for s in self.found.get(&o.item.uri).into_iter().flatten() { if !v.iter().any(|x| x.uri == s.uri) { v.push(s.clone()); } }
        let sub = if playing { "Playing now, next, and heard before" } else if v.is_empty() { o.item.sub.as_str() } else { "Songs heard from it so far" }.to_string();
        if self.songs.items.borrow().iter().map(|s| &s.uri).ne(v.iter().map(|s| &s.uri)) { self.songs = Songs::new(&self.art, true, v, &self.shown_song); }
        if self.page() != Page::Detail { return; }
        let m = self.songs.clone();
        self.on(|a| {
            let mut d = a.get_detail();
            if d.sub != sub.as_str() { d.sub = sub.into(); a.set_detail(d); }
            a.set_tracks_note("Spotify doesn't show apps the songs in this playlist. Press Play, and what's playing and what's next will show here.".into());
            a.set_track_count(m.row_count() as i32); a.set_tracks(ModelRc::from(m));
        });
    }

    // ---- moving around --------------------------------------------------------------------

    pub fn go(&mut self, p: Page) {
        let from = self.page();
        if self.entry && p != Page::Search { self.end_entry(); }
        self.on(|a| { a.set_player_open(false); a.set_lyrics_open(false); a.set_sheet(Sheet::None); });
        if from != p && from != Page::Setup { self.trail.push(from); if self.trail.len() > 12 { self.trail.remove(0); } }
        if p == Page::Home { self.trail.clear(); }
        if p != Page::Detail { self.before.clear(); }
        self.on(|a| { a.set_page(p); a.set_quick(false); a.set_setting_edit(false); a.set_player_sel("".into()); });
        if p == Page::Search && self.on(|a| a.get_query().is_empty()) == Some(true) { self.type_here(); } else { self.put_away(); }
        match p {
            Page::Notes => { self.on(|a| a.set_notice_open(-1)); self.show_notes(); self.ask_notes(); }
            Page::Weather => self.show_weather(),
            Page::Library => self.show_tab(self.tab()),
            Page::Settings => self.show_settings(),
            Page::Detail => {
                let m = self.songs.clone();
                self.on(|a| { a.set_track_count(m.row_count() as i32); a.set_tracks_art(m.show_art); a.set_tracks(ModelRc::from(m)); });
                self.settle();
                self.show_hidden();
            }
            _ => {}
        }
    }
    fn back(&mut self) {
        let Some((page, sheet, lyr, player)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_lyrics_open(), a.get_player_open())) else { return };
        if self.on(|a| a.get_quick()) == Some(true) { if self.on(|a| a.get_quick_edit()) == Some(true) { self.on(|a| a.set_quick_edit(false)); } else { self.show_quick(false); } return; }
        if sheet != Sheet::None { self.on(|a| a.set_sheet(Sheet::None)); return; }
        if player && self.on(|a| !a.get_player_sel().is_empty()) == Some(true) { self.on(|a| a.set_player_sel("".into())); return; }
        if !player && self.on(|a| a.get_keyboard()) == Some(true) { return self.put_away(); }
        if !player && page == Page::Settings && self.on(|a| a.get_setting_edit()) == Some(true) { self.on(|a| a.set_setting_edit(false)); return; }
        if !player && page == Page::Notes && self.on(|a| a.get_notice_open() >= 0) == Some(true) { self.on(|a| a.set_notice_open(-1)); return self.settle(); }
        if player && lyr { self.on(|a| a.set_lyrics_open(false)); return; }
        if player { self.on(|a| a.set_player_open(false)); return; }
        if page == Page::Setup { return self.skip_link(); }
        if page == Page::Detail {
            if let Some((old, player)) = self.before.pop() {
                match old { Some(i) => self.show_item(i), None => { let p = self.trail.pop().unwrap_or(Page::Home); self.go(p); self.trail.pop(); } }
                if player { self.on(|a| a.set_player_open(true)); }
                return;
            }
        }
        match self.trail.pop() { Some(p) => { self.go(p); self.trail.pop(); } None if page == Page::Home => { self.on(|a| if a.get_has_track() { a.set_player_open(true) }); } None => self.go(Page::Home) }
    }

    pub fn input(&mut self, i: Input) {
        perf::input();
        let slept = self.on(|a| a.get_sheet() == Sheet::Saver).unwrap_or(false);
        self.touched = Instant::now();
        if self.update.running { if let (Input::Back, false) = (&i, self.update.busy()) { STOP.store(true, Ordering::Relaxed); } return; }
        if self.on(|a| a.get_call() == "ringing") == Some(true) {
            // a call waits for its own press, not for one that was on its way to the music
            let ready = self.call.as_ref().is_some_and(|c| c.since.elapsed() > Duration::from_millis(700));
            return match i {
                Input::Knob(n) => { self.on(|a| a.set_call_sel(i32::from(n > 0))); }
                Input::Press(true) if ready => { let s = self.on(|a| a.get_call_sel()).unwrap_or(0); self.do_call(s); }
                Input::Back => self.show_call(""),
                _ => {}
            };
        }
        if i == Input::Back && self.note.is_some() { return self.hide_note(); }
        if slept && !matches!(i, Input::Knob(_) | Input::Top(_)) { self.on(|a| a.set_sheet(Sheet::None)); return; }
        match i {
            Input::Knob(n) => { self.turn(n); self.settle(); }
            Input::Press(true) => {
                // on the player a long press does something else, so a short one counts when it ends
                let player = self.on(|a| a.get_player_open() && a.get_sheet() == Sheet::None && !a.get_quick() && a.get_player_sel().is_empty()).unwrap_or(false);
                if !player { return self.press(); }
                self.pressed = true;
                self.later("long", 450, |s| if std::mem::take(&mut s.pressed) { s.long_press(); });
            }
            Input::Press(false) => if std::mem::take(&mut self.pressed) { self.timers.remove("long"); self.press(); },
            Input::Back => self.back(),
            Input::Preset(n, true) => {
                self.held = Some((n, Instant::now()));
                self.later("held", 650, |s| if let Some((n, _)) = s.held.take() { s.store_preset(n); });
            }
            Input::Preset(n, false) => if self.held.take().is_some() { self.timers.remove("held"); self.play_preset(n); },
            Input::Top(true) => self.top_down = Some(Instant::now()),
            Input::Top(false) => if let Some(t) = self.top_down.take() {
                if t.elapsed() > Duration::from_millis(600) { let open = self.on(|a| a.get_quick()).unwrap_or(false); self.show_quick(!open); self.on(|a| a.set_knob_mode(true)); } else { self.on(|a| a.set_sheet(if a.get_sheet() == Sheet::Saver { Sheet::None } else { Sheet::Saver })); }
            },
        }
    }

    fn turn(&mut self, n: i32) {
        let Some((page, sheet, player)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open())) else { return };
        let step = |v: i32, lo: i32, len: i32| (v + n).clamp(lo, (len - 1).max(lo));
        if page != Page::Setup && self.on(|a| a.get_quick()) == Some(true) {
            let (at, edit) = self.on(|a| { a.set_knob_mode(true); (a.get_quick_sel(), a.get_quick_edit()) }).unwrap_or_default();
            return match (edit, at) { (true, 0) => self.set_bright(self.settings.brightness + n * 5), (true, _) => self.set_sleep(n), _ => { self.on(|a| a.set_quick_sel(step(at, 0, 5))); } };
        }
        if sheet == Sheet::None && player && self.on(|a| !a.get_player_sel().is_empty()) == Some(true) { return self.move_on_player(n); }
        if sheet == Sheet::Saver || (sheet == Sheet::None && player) { return self.turn_volume(n); }
        if self.on(|a| a.get_knob_mode()) == Some(false) && !(sheet == Sheet::None && self.on(|a| a.get_keyboard()) == Some(true)) && self.catch_up(page, sheet) { return; }
        self.on(|a| a.set_knob_mode(true));
        if sheet == Sheet::None && self.on(|a| a.get_keyboard()) == Some(true) { self.on(|a| a.set_key_sel((a.get_key_sel() + n).rem_euclid(self.caps.len().max(1) as i32))); return; }
        match (sheet, page) {
            (Sheet::Queue, _) => { self.on(|a| a.set_queue_sel(step(a.get_queue_sel(), 0, a.get_queue_count()))); }
            (Sheet::People, _) => { self.on(|a| a.set_people_sel(step(a.get_people_sel(), 0, a.get_people().row_count() as i32))); }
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
            (_, Page::Library) if self.tab() == 3 => { self.on(|a| a.set_track_sel(step(a.get_track_sel(), -4, a.get_track_count()))); }
            // the four tabs come before the first cover, and the buttons before the first song
            (_, Page::Library) => { self.on(|a| a.set_grid_sel(step(a.get_grid_sel(), -4, a.get_grid_count()))); }
            (_, Page::Detail) => { self.on(|a| {
                let mut to = step(a.get_track_sel(), -3, a.get_track_count());
                if to == -1 && !a.get_detail_can_save() { to = if n > 0 && a.get_track_count() > 0 { 0 } else { -2 }; }
                a.set_track_sel(to);
            }); }
            (_, Page::Search) => { self.on(|a| a.set_result_sel(step(a.get_result_sel(), -1, a.get_result_count()))); }
            (_, Page::Notes) => { self.on(|a| {
                let to = step(a.get_notice_sel(), 0, a.get_notices().row_count() as i32);
                a.set_notice_sel(to); if a.get_notice_open() >= 0 { a.set_notice_open(to); }
            }); }
            (_, Page::Settings) if self.on(|a| a.get_setting_edit()) == Some(true) => { let i = self.on(|a| a.get_setting_sel()).unwrap_or(0); self.pick_setting(i as usize, n) }
            (_, Page::Settings) => { self.on(|a| a.set_setting_sel(step(a.get_setting_sel(), 0, a.get_settings().row_count() as i32))); }
            _ => {}
        }
    }

    /// After a finger has moved a list, the knob goes on from what is on the screen now, and not from where it was.
    /// The first step then only shows the place.
    fn catch_up(&mut self, page: Page, sheet: Sheet) -> bool {
        let tab = self.tab();
        let see = |k: &str| self.in_view.get(k).copied().unwrap_or((0, 99));
        let near = |sel: i32, count: i32, (first, fit): (i32, i32)| (sel >= 0 || first > 0) && count > 0 && !(first..first + fit.max(1)).contains(&sel);
        let shelves: Vec<i32> = self.shelves.iter().map(|x| x.1 as i32).collect();
        let (top, touched) = (self.top_shelf as i32, self.touched_shelf.take());
        let moved = self.on(|a| {
            let last = |i: i32, n: i32| i.clamp(0, (n - 1).max(0));
            match (sheet, page) {
                (Sheet::Queue, _) => { let v = see("queue"); let n = a.get_queue_count(); if !near(a.get_queue_sel(), n, v) { return false; } a.set_queue_sel(last(v.0, n)); }
                (Sheet::None, Page::Home) => {
                    let (s, c) = (a.get_home_shelf(), a.get_home_card());
                    let to = touched.unwrap_or(if (top..top + 2).contains(&s) { s } else { top });
                    let first = shelves.get(to as usize).copied().unwrap_or(0);
                    if to == s && (first..first + 4).contains(&c) { return false; }
                    a.set_home_shelf(to); a.set_home_card(if to == s && (first..first + 4).contains(&c) { c } else { first });
                }
                (Sheet::None, Page::Library) if tab < 3 => { let v = see("grid"); let n = a.get_grid_count(); if !near(a.get_grid_sel(), n, v) { return false; } a.set_grid_sel(last(v.0, n)); }
                (Sheet::None, Page::Library | Page::Detail) => { let v = see("tracks"); let n = a.get_track_count(); if !near(a.get_track_sel(), n, v) { return false; } a.set_track_sel(last(v.0, n)); }
                (Sheet::None, Page::Search) => { let v = see("results"); let n = a.get_result_count(); if !near(a.get_result_sel(), n, v) { return false; } a.set_result_sel(last(v.0, n)); }
                (Sheet::None, Page::Notes) => { let v = see("notices"); let n = a.get_notices().row_count() as i32; if a.get_notice_open() >= 0 || !near(a.get_notice_sel(), n, v) { return false; } a.set_notice_sel(last(v.0, n)); }
                (Sheet::None, Page::Settings) => { let v = see("settings"); let n = a.get_settings().row_count() as i32; if !near(a.get_setting_sel(), n, v) { return false; } a.set_setting_sel(last(v.0, n)); }
                _ => return false,
            }
            true
        }) == Some(true);
        if moved { self.on(|a| a.set_knob_mode(true)); }
        moved
    }
    /// A press on a shelf beside its cards.
    fn point(&mut self, i: i32) {
        let first = self.shelves.get(i as usize).map_or(0, |x| x.1 as i32);
        self.touched_shelf = None;
        self.on(|a| { a.set_home_shelf(i); a.set_home_card(first); a.set_knob_mode(true); });
        self.settle();
    }

    fn press(&mut self) {
        let Some((page, sheet, player, knob)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open(), a.get_knob_mode())) else { return };
        if page == Page::Setup { if self.on(|a| a.get_step()) == Some(SetupStep::Confirm) { self.confirm_pin(true); } return; }
        if self.on(|a| a.get_quick()) == Some(true) {
            let i = self.on(|a| a.get_quick_sel()).unwrap_or(0);
            if knob && matches!(i, 0 | 2) { self.on(|a| a.set_quick_edit(!a.get_quick_edit())); } else if knob { self.quick_do(i); } else { self.play_pause(); }
            return;
        }
        if sheet == Sheet::None && player {
            if self.on(|a| !a.get_player_sel().is_empty()) == Some(true) { return self.press_on_player(); }
            return self.play_pause();
        }
        if !knob { return self.play_pause(); }
        if sheet == Sheet::None && self.on(|a| a.get_keyboard()) == Some(true) { let i = self.on(|a| a.get_key_sel()).unwrap_or(0).max(0) as usize; return self.key(i, false); }
        match (sheet, page) {
            (Sheet::Queue, _) => { let i = self.on(|a| a.get_queue_sel()).unwrap_or(0); self.play_queue(i as usize) }
            (Sheet::People, _) => { let i = self.on(|a| a.get_people_sel()).unwrap_or(0); self.pick_person(i.max(0) as usize) }
            (Sheet::Devices, _) => { let i = self.on(|a| a.get_device_sel()).unwrap_or(0); if let Some(d) = self.devices.get(i as usize) { let id = d.id.clone(); self.pick_device(id) } }
            (_, Page::Home) => { let u = self.on(|a| a.get_shelves().row_data(a.get_home_shelf() as usize).and_then(|s| s.cards.row_data(a.get_home_card() as usize)).map(|c| c.uri.to_string())).flatten(); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Library) if self.on(|a| if a.get_tab() < 3 { a.get_grid_sel() } else { a.get_track_sel() }).is_some_and(|i| i < 0) => {
                let i = self.on(|a| if a.get_tab() < 3 { a.get_grid_sel() } else { a.get_track_sel() }).unwrap_or(-4);
                self.show_tab((i + 4) as usize);
                self.on(|a| if a.get_tab() < 3 { a.set_grid_sel(i) } else { a.set_track_sel(i) });
            }
            (_, Page::Library) if self.tab() < 3 => { let i = self.on(|a| a.get_grid_sel()).unwrap_or(0) as usize; let u = self.grid.items.borrow().get(i).map(|i| i.uri.clone()); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Library | Page::Detail) => match self.on(|a| a.get_track_sel()).unwrap_or(0) { -3 => self.play_open(false), -2 => self.play_open(true), -1 => self.save_open(), i => self.play_track(i as usize) },
            (_, Page::Search) if self.on(|a| a.get_result_sel()).unwrap_or(-1) < 0 => self.type_here(),
            (_, Page::Notes) => { let i = self.on(|a| if a.get_notice_open() >= 0 { -1 } else { a.get_notice_sel() }).unwrap_or(-1); self.read_note(i); }
            (_, Page::Weather) => if self.on(|a| a.get_temp().is_empty()) == Some(true) { self.begin_entry() } else { self.play_pause() },
            (_, Page::Search) => { let u = self.on(|a| a.get_results().row_data(a.get_result_sel().max(0) as usize).map(|c| c.uri.to_string())).flatten(); if let Some(u) = u { self.open_uri(&u) } }
            (_, Page::Settings) => {
                let i = self.on(|a| a.get_setting_sel()).unwrap_or(0);
                // a row with a value is taken hold of, turned, and let go; any other row acts at once
                if self.on(|a| a.get_settings().row_data(i as usize).is_some_and(|r| r.kind == "step")) == Some(true) { self.on(|a| a.set_setting_edit(!a.get_setting_edit())); } else { self.pick_setting(i as usize, 0) }
            }
            _ => {}
        }
    }

    // ---- presets --------------------------------------------------------------------------

    fn play_preset(&mut self, n: u8) {
        if let Some(b) = self.settings.buttons.get(&n).cloned() {
            return match b.as_str() {
                "home" => self.go(Page::Home), "library" => self.go(Page::Library), "search" => self.go(Page::Search),
                "weather" | "radar" => self.go(Page::Weather),
                "lyrics" => { self.on(|a| a.set_player_open(true)); self.open_lyrics() }
                "like" => self.like(),
                "shuffle" => self.toggle_shuffle(), "next" => self.skip(true), "previous" => self.skip(false),
                _ => { self.on(|a| a.set_sheet(Sheet::Saver)); }
            };
        }
        match self.settings.presets.get(&n).cloned() {
            Some(p) if self.linked() => {
                self.toast(&format!("Playing {}", p.name));
                self.play(if p.uri.starts_with("spotify:track:") { json!({"uris": [p.uri]}) } else { json!({"context_uri": p.uri}) });
            }
            _ if !self.linked() => self.toast("Link Spotify in the phone app to use the preset buttons"),
            _ => self.toast(&format!("Hold button {n} to keep what's playing on it")),
        }
    }
    fn store_preset(&mut self, n: u8) {
        if !self.linked() { return self.toast("Link Spotify in the phone app to use the preset buttons"); }
        let open = (self.page() == Page::Detail && !self.on(|a| a.get_player_open()).unwrap_or(false)).then(|| self.open.as_ref().map(|o| (o.item.uri.clone(), o.item.title.clone()))).flatten();
        let playing = self.sp.song.as_ref().map(|s| {
            let c = &self.sp.context;
            match self.find(c) { Some(i) => (i.uri, i.title), None if c.starts_with("spotify:album:") => (c.clone(), s.album.clone()), None if c.starts_with("spotify:playlist:") => (c.clone(), "this playlist".into()), None => (s.uri.clone(), s.title.clone()) }
        });
        match open.or(playing) {
            Some((uri, name)) => { self.toast(&format!("Button {n} now plays {name}")); self.settings.buttons.remove(&n); self.settings.presets.insert(n, Preset { uri, name }); self.settings.save(); }
            None => self.toast("Play or open something first"),
        }
    }

    // ---- search and typing ----------------------------------------------------------------

    /// A finger on the keyboard: 0 down, 1 moved, 2 up, 3 never mind. `x` counts keys and `y` rows.
    fn key_touch(&mut self, what: i32, x: f32, y: f32) {
        let i = Keys::at(&self.caps, x, y);
        let was = self.on(|a| { a.set_knob_mode(false); a.get_key_down() }).unwrap_or(-1);
        match what {
            1 if self.glides(x, y) => {}
            0 | 1 => {
                if what == 0 { self.way = vec![(x, y)]; }
                if what == 1 && (was < 0 || was == i as i32) { return; }
                // sliding off a key that has done its work does not start another
                if what == 1 && self.typed { return; }
                self.typed = false;
                self.on(|a| a.set_key_down(i as i32));
                self.hold_key(i, 420);
            }
            _ => {
                self.timers.remove("key");
                self.on(|a| a.set_key_down(-1));
                if std::mem::take(&mut self.gliding) { return self.glided(what == 2); }
                if what == 2 && was >= 0 && !std::mem::take(&mut self.typed) { self.key(was as usize, false); }
            }
        }
    }
    /// Whether the finger is gliding over the letters rather than pressing one.
    fn glides(&mut self, x: f32, y: f32) -> bool {
        if self.typed || self.way.is_empty() || (self.way.len() == 1 && self.on(|a| a.get_key_down()) == Some(-1)) { return false; }
        self.way.push((x, y));
        if !self.gliding {
            let from = self.caps.get(Keys::at(&self.caps, self.way[0].0, self.way[0].1));
            let far = self.way.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum::<f32>();
            if far < 1.3 || !from.is_some_and(|c| c.kind.is_empty() && c.label.chars().all(char::is_alphabetic)) { return false; }
            self.gliding = true;
            self.timers.remove("key");
            self.on(|a| a.set_key_down(-1));
        }
        let dots: Vec<Dot> = self.way[self.way.len().saturating_sub(12)..].iter().map(|p| Dot { x: p.0, y: p.1 }).collect();
        self.on(|a| a.set_glide(ModelRc::new(VecModel::from(dots))));
        true
    }
    /// The finger is up: look for the word, away from the drawing.
    fn glided(&mut self, count: bool) {
        self.on(|a| a.set_glide(ModelRc::default()));
        let trail = std::mem::take(&mut self.way);
        let Some(words) = self.words.clone().filter(|_| count) else { return };
        let gen = self.generation;
        self.job(move || {
            let found = words.read(&trail);
            ui(move |s| if s.generation == gen { if found.is_empty() { s.show_guesses(vec![]); } else { s.put_word(found, 0); } });
        });
    }
    /// Puts the word where the cursor is, or in place of the one that was put there last.
    fn put_word(&mut self, words: Vec<String>, i: usize) {
        let mut q: Vec<char> = self.on(|a| a.get_query().to_string()).unwrap_or_default().chars().collect();
        let mut at = self.cursor.min(q.len());
        let capital = match self.last_word.take() {
            Some((from, long)) if i > 0 => { let c = q.get(from).is_some_and(|c| c.is_uppercase()); q.drain(from..(from + long).min(q.len())); at = from; c }
            _ => self.keys.shift != Shift::Off,
        };
        if at > 0 && !q[at - 1].is_whitespace() { q.insert(at, ' '); at += 1; }
        let w: Vec<char> = words[i].chars().enumerate().map(|(n, c)| if n == 0 && capital { c.to_ascii_uppercase() } else { c }).collect();
        if q.len() + w.len() > 60 { return; }
        let from = at;
        for c in &w { q.insert(at, *c); at += 1; }
        if self.keys.shift == Shift::Once { self.keys.shift = Shift::Off; self.show_keys(); }
        self.typed_text(q.into_iter().collect(), at);
        self.last_word = Some((from, w.len()));
        self.show_guesses(words);
    }
    fn show_guesses(&mut self, w: Vec<String>) {
        self.on(|a| a.set_guesses(ModelRc::new(VecModel::from(w.iter().map(|w| w.as_str().into()).collect::<Vec<slint::SharedString>>()))));
        self.guesses = w;
    }
    fn guess(&mut self, i: usize) {
        let mut w = std::mem::take(&mut self.guesses);
        if i == 0 || i >= w.len() { return self.show_guesses(vec![]); }
        w.swap(0, i);
        // the one that was there stays among them
        let (first, rest) = (w[0].clone(), w[1..].to_vec());
        let mut v = vec![first.clone(), first]; v.extend(rest);
        self.put_word(v, 1);
        let mut g = std::mem::take(&mut self.guesses); g.remove(0);
        self.show_guesses(g);
    }

    /// Delete goes on for as long as it is held; a letter gives the small sign in its corner.
    fn hold_key(&mut self, i: usize, ms: u64) {
        self.later("key", ms, move |s| {
            if s.on(|a| a.get_key_down()) != Some(i as i32) { return; }
            let kind = s.caps.get(i).map(|c| c.kind.to_string()).unwrap_or_default();
            if !matches!(kind.as_str(), "" | "back" | "shift") { return; }
            s.typed = true;
            s.key(i, true);
            if kind == "back" { s.hold_key(i, 70); }
        });
    }
    fn key(&mut self, i: usize, held: bool) {
        let Some(c) = self.caps.get(i).cloned() else { return };
        let was = self.keys.shift;
        let done = self.keys.press(&c, held);
        if !self.guesses.is_empty() { self.show_guesses(vec![]); }
        let word = self.last_word.take();
        if done == Do::Again || was != self.keys.shift || c.kind == "space" { self.show_keys(); }
        let mut q: Vec<char> = self.on(|a| a.get_query().to_string()).unwrap_or_default().chars().collect();
        let mut at = self.cursor.min(q.len());
        match done {
            Do::Again => return,
            Do::Go => { self.put_away(); self.on(|a| a.set_result_sel(if a.get_result_count() > 0 && a.get_knob_mode() { 0 } else { -1 })); return; }
            // a word that was glided goes as a whole
            Do::Back => match word { Some((from, long)) if at == from + long => { q.drain(from..at); at = from; } _ => { if at == 0 { return; } at -= 1; q.remove(at); } },
            Do::Type(t) => { if (t == " " && (at == 0 || q[at - 1] == ' ')) || q.len() >= 60 { return; } for c in t.chars() { q.insert(at, c); at += 1; } }
        }
        self.typed_text(q.into_iter().collect(), at);
    }
    /// The cursor goes in front of this letter.
    fn set_cursor(&mut self, at: usize) {
        self.cursor = at;
        self.on(|a| { let q = a.get_query(); let q = q.as_str(); a.set_query_length(q.chars().count() as i32); a.set_query_before(q.chars().take(at).collect::<String>().into()); });
    }
    /// ... that a finger is nearest to.
    fn cursor_to(&mut self, x: f32) {
        let n = self.on(|a| a.get_query().chars().count()).unwrap_or(0);
        let at = self.widths.iter().take(n + 1).enumerate().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(n, |x| x.0);
        if at != self.cursor { self.set_cursor(at); }
    }
    fn typed_text(&mut self, q: String, at: usize) {
        // as on a phone: a new text starts with a capital
        let first = if q.is_empty() { Shift::Once } else { self.keys.shift };
        if first != self.keys.shift { self.keys.shift = first; self.show_keys(); }
        self.on(|a| { a.set_query(q.as_str().into()); a.set_searching(true); a.set_result_sel(-1); });
        self.set_cursor(at);
        self.generation += 1;
        if q.trim().is_empty() { self.timers.remove("search"); return self.set_results(vec![]); }
        self.later("search", 320, |s| s.search());
    }
    fn show_keys(&mut self) {
        self.caps = self.keys.caps();
        let (caps, shift) = (self.caps.clone(), self.keys.shift != Shift::Off);
        self.on(|a| {
            a.set_shift(shift);
            let m = a.get_keys();
            // the keys stay and only their letters change
            match m.as_any().downcast_ref::<VecModel<Cap>>() { Some(old) if old.row_count() == caps.len() => for (i, c) in caps.into_iter().enumerate() { if old.row_data(i).as_ref() != Some(&c) { old.set_row_data(i, c); } }, _ => a.set_keys(ModelRc::new(VecModel::from(caps))) }
        });
    }
    fn put_away(&mut self) {
        self.timers.remove("key");
        finger::FREE.store(u32::MAX, Ordering::Relaxed);
        (self.gliding, self.last_word) = (false, None);
        self.way.clear();
        if !self.guesses.is_empty() { self.show_guesses(vec![]); }
        self.on(|a| { a.set_keyboard(false); a.set_key_down(-1); a.set_glide(ModelRc::default()); });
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
        if !self.linked() { self.on(|a| a.set_searching(false)); return self.toast("Link Spotify in the phone app to search"); }
        self.ask(move |s| s.search(&q), move |s, r| if s.generation == gen { match r { Ok(v) => s.set_results(v), Err(e) => { s.set_results(vec![]); s.failed(&e) } } });
    }
    fn set_results(&mut self, v: Vec<Item>) {
        self.results = v.clone();
        let n = v.len() as i32;
        let m = Cards::new(&self.art, SMALL, v);
        self.on(|a| { a.set_results(ModelRc::from(m)); a.set_result_count(n); a.set_searching(false); });
    }
    fn type_here(&mut self) {
        self.keys = Keys::default();
        if self.words.is_none() {
            let own: Vec<String> = self.cache.names();
            self.job(move || { let w = Arc::new(Words::new(own.iter().map(String::as_str))); ui(move |s| s.words = Some(w)); });
        }
        if self.on(|a| a.get_query().is_empty()) == Some(true) { self.keys.shift = Shift::Once; }
        self.show_keys();
        let ((_, h), below) = (models::window(), models::BELOW / models::scale());
        let top = h - (h - below).min(216.0);
        finger::FREE.store(top as u32, Ordering::Relaxed);
        self.on(|a| { a.set_key_sel(0); a.set_key_down(-1); a.set_keyboard(true); });
    }
    fn begin_entry(&mut self) { self.go(Page::Search); self.entry = true; self.on(|a| { a.set_entry_title("Type your town for the weather".into()); a.set_query("".into()); }); self.type_here(); self.set_cursor(0); self.set_results(vec![]); }
    fn end_entry(&mut self) { self.entry = false; self.on(|a| { a.set_entry_title("".into()); a.set_query("".into()); }); self.set_cursor(0); self.set_results(vec![]); }
    fn pick_place(&mut self, i: usize) {
        let Some(p) = self.places.get(i).cloned() else { return };
        self.toast(&format!("Weather set to {}", p.name));
        self.settings.place = Some(p);
        self.settings.save();
        let from = if self.trail.last() == Some(&Page::Weather) { Page::Weather } else { Page::Settings };
        self.show_weather();
        self.go(from);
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
        let rain = |r: Option<i64>| r.map_or(String::new(), |r| format!("{r}%"));
        let days: Vec<Day> = w.days.iter().map(|d| Day { name: d.name.as_str().into(), icon: d.icon.into(), high: format!("{}°", d.high).into(), low: format!("{}°", d.low).into(), rain: rain(d.rain).into() }).collect();
        let hours: Vec<Hour> = w.hours.iter().map(|h| Hour { time: self.hour(h.hour).into(), icon: h.icon.into(), temp: format!("{}°", h.temp).into(), rain: rain(h.rain).into() }).collect();
        let town = self.settings.place.as_ref().map(|p| p.name.split(',').next().unwrap_or("").to_string()).unwrap_or_default();
        self.on(|a| {
            a.set_weather_note(if town.is_empty() { "Choose a town, and its weather shows here." } else { "Waiting for the weather" }.into());
            if w.icon.is_empty() { return; }
            a.set_temp(format!("{}°", w.temp).into()); a.set_sky(w.icon.into()); a.set_place(town.into()); a.set_days(ModelRc::new(VecModel::from(days))); a.set_hours(ModelRc::new(VecModel::from(hours)));
            a.set_sky_text(w.sky.into()); a.set_high_low(format!("High {}°, low {}°", w.high, w.low).into()); a.set_feels(format!("{}°", w.feels).into());
            a.set_wind(format!("{} {}", w.wind, if self.settings.fahrenheit { "mph" } else { "km/h" }).into()); a.set_humidity(format!("{}%", w.humidity).into());
        });
    }
    fn hour(&self, h: i8) -> String { if self.settings.clock_24h { format!("{h:02}:00") } else { format!("{} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) } }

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
        let was = self.on(|a| a.get_clock());
        self.show_clock();
        if self.page() == Page::Notes && self.on(|a| a.get_clock()) != was { self.show_notes(); }
        if self.online {
            let due: Vec<&'static str> = self.again.iter().filter(|(_, t)| **t <= Instant::now()).map(|(k, _)| *k).collect();
            for k in due {
                self.again.remove(k);
                match k { "library" => self.refresh_library(), "weather" => self.refresh_weather(), "cover" => self.cover_again(), _ => self.want_lyrics() }
            }
        }
        if self.on(|a| a.get_quick()) == Some(true) { self.show_quick_values(); }
        if self.sleep.is_some_and(|s| s.0 <= Instant::now()) { self.sleep = None; if self.clock().playing { self.play_pause(); } }
        let idle = self.touched.elapsed();
        let playing = self.clock().playing;
        let Some((page, sheet, player)) = self.on(|a| (a.get_page(), a.get_sheet(), a.get_player_open())) else { return };
        if page != Page::Setup && sheet == Sheet::None {
            if playing && !player && idle > Duration::from_secs(60) {
                if self.entry { self.go(Page::Home); }
                self.put_away();
                self.on(|a| { a.set_quick(false); a.set_player_open(true); });
            }
            let m = self.settings.saver_minutes;
            if !playing && m > 0 && idle > Duration::from_secs(m as u64 * 60) { self.put_away(); self.on(|a| { a.set_quick(false); a.set_sheet(Sheet::Saver) }); }
        }
        if self.log_perf { let r = perf::take(); if r.moving { eprintln!("frames: {r:?}"); } }
        if self.show_perf {
            let r = perf::take();
            // when nothing moves, the last numbers stay up to be read
            if r.moving { self.on(|a| { a.set_perf_a(format!("{}{}", if r.software { "NOT ON THE GRAPHICS CHIP   " } else { "" }, r.rate()).into()); a.set_perf_b(format!("{}   knob to picture {:.0} ms   app {} MB", r.cost(), r.answer, perf::memory_mb()).into()); }); }
        }
        // asked for over the USB login
        if let Ok(which) = std::fs::read_to_string("/run/thingrevived/tour") {
            let _ = std::fs::remove_file("/run/thingrevived/tour");
            crate::tour::start(self.window.clone(), which.trim() == "all", self.settings.size);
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
            BtEvent::App(v, blob) => self.on_app(v, blob),
            BtEvent::AppGone => {
                (self.side.app, self.side.app_online, self.side.player, self.side.liked, self.side.queue) = (false, false, None, None, false);
                self.call = None; self.show_call("");
                self.waiting_notes.clear(); self.notes_known = false;
                self.on(|a| { a.set_app_on(false); a.set_phone_battery(-1); a.set_notice_count(0); a.set_notice_open(-1); });
                self.show_notes();
                self.check_online();
            }
            BtEvent::Status(on, battery) => if self.side.app { self.on(|a| a.set_phone_on(true)); } else { self.on(|a| { a.set_phone_on(on); a.set_phone_battery(battery.map_or(-1, i32::from)); }); }
            BtEvent::MediaLink(on) => { self.side.media = on; if !on { let c = self.side.clock; self.side.clock.set(c.now(), c.length, false); } self.show_playing(); }
            BtEvent::Media(m) => self.on_media(m),
        }
    }
    fn check_online(&mut self) { let on = self.side.app && self.side.app_online; if on != self.online { self.set_online(on); } else if self.page() == Page::Setup { self.setup_next(); } }

    /// What the phone app says unasked.
    fn on_app(&mut self, v: Value, blob: Vec<u8>) {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        match v["news"].as_str().unwrap_or("") {
            what @ ("hello" | "status") => {
                if what == "hello" {
                    self.side.app = true;
                    if v["protocol"].as_i64() != Some(link::PROTOCOL) { self.toast("Update the phone app and the Car Thing to the same version"); }
                    self.on(|a| { a.set_app_on(true); a.set_phone_on(true); });
                }
                if let Some(ms) = v["time"].as_i64() { device::set_time(ms); }
                let z = text("zone");
                if !z.is_empty() && self.settings.timezone != z { self.set_zone(z); }
                if let Some(b) = v["battery"].as_i64() { self.on(|a| a.set_phone_battery(b as i32)); }
                if what == "hello" { self.offered(&v["car"]); }
                self.side.app_online = v["online"] == true;
                self.side.days = v["days"].as_i64().unwrap_or(0);
                let linked = v["linked"] == true;
                if linked != self.spotify.linked() || what == "hello" {
                    let was = self.on(|a| a.get_linked());
                    self.spotify.set_linked(linked);
                    if self.settings.phone_linked != linked { self.settings.phone_linked = linked; self.settings.save(); }
                    if was != Some(linked) { self.sync_link(); }
                    if linked && self.page() == Page::Setup { self.settings.setup_done = true; self.settings.save(); self.go(Page::Home); self.trail.clear(); self.toast("Spotify is linked"); }
                    if linked && was != Some(true) && self.online { let _ = self.poll.send(()); self.refresh_library(); }
                }
                if self.page() == Page::Settings { self.show_settings(); }
                self.check_online();
            }
            "playing" => {
                let title = text("title");
                let (ms, len) = (v["at"].as_u64().unwrap_or(0) as u32, v["length"].as_u64().unwrap_or(0) as u32);
                if title.is_empty() { self.side.player = None; self.side.clock.set(0, 0, false); self.side.song = avrcp::Song::default(); if self.linked() { let _ = self.poll.send(()); } self.show_playing(); return; }
                let (was, away) = (self.side.clock, self.side.player.as_ref().is_some_and(|p| p.away));
                self.side.player = Some(Playing { name: text("app"), seek: v["seek"] == true, away: v["away"] == true });
                (self.side.shuffle, self.side.liked, self.side.queue) = (v["shuffle"].as_bool(), v["liked"].as_bool(), v["queue"] == true);
                self.side.repeat = v["repeat"].as_str().map(|r| match r { "track" => 2, "context" => 3, _ => 1 });
                let s = avrcp::Song { title, artist: text("artist"), album: text("album"), duration_ms: len, art_handle: String::new() };
                let other = s.title != self.side.song.title || s.artist != self.side.song.artist || s.duration_ms != self.side.song.duration_ms;
                if other { self.on_player(avrcp::Event::Song(s)); }
                self.on_player(avrcp::Event::Position(ms, len, v["on"] == true));
                if self.linked() && (other || was.playing != self.side.clock.playing || ms.abs_diff(was.now()) > 1500 || away != (v["away"] == true)) { self.told = Some(Instant::now()); self.follow_phone(); }
                // the player has got its cover, or a better one
                let cover = v["cover"].as_i64().unwrap_or(0);
                if std::mem::replace(&mut self.side.cover, cover) != cover && !other { self.cover_again(); }
            }
            "update.start" => { self.offered(&v["car"]); self.start_update(); }
            "note" => if self.settings.pop_ups && self.page() != Page::Setup {
                let icon = crate::art::icon(&blob);
                self.note = Some(text("key"));
                self.on(|a| {
                    a.set_note_app(text("app").into()); a.set_note_title(text("title").into()); a.set_note_text(text("text").into());
                    a.set_note_has_icon(icon.is_some()); if let Some(i) = icon { a.set_note_icon(Image::from_rgba8(i)); }
                    a.set_note_shown(true);
                });
                self.later("note", 7000, State::hide_note);
            },
            // something came or went. The list itself is asked for once somebody looks at it
            "notes" => { self.on(|a| a.set_notice_count(v["count"].as_i64().unwrap_or(0) as i32)); if self.page() == Page::Notes { self.ask_notes(); } }
            "note.gone" => if self.note.as_deref() == Some(&text("key")) { self.hide_note(); },
            "call" => {
                let (key, running) = (text("key"), v["running"] == true);
                if self.call.as_ref().is_some_and(|c| c.key == key && c.running == running) { return; }
                self.call = Some(Call { key, running, since: Instant::now() });
                self.on(|a| { a.set_call_name(text("name").into()); a.set_call_app(text("app").into()); a.set_call_sel(1); });
                self.show_call(if running { "running" } else { "ringing" });
                if running { self.later("call", 5000, |s| s.show_call("")); } else { self.timers.remove("call"); self.on(|a| if a.get_sheet() == Sheet::Saver { a.set_sheet(Sheet::None) }); }
            }
            "call.gone" => if self.call.as_ref().is_some_and(|c| c.key == text("key")) { self.call = None; self.show_call(""); },
            _ => {}
        }
    }
    // ---- the page with all that waits on the phone -------------------------------------------

    /// None of it is written down here or logged, and it goes with the connection.
    fn ask_notes(&mut self) {
        if !self.side.app { return; }
        self.job(|| {
            let r = crate::net::json("notes", json!({}), 8);
            ui(move |s| match r {
                Ok(v) => {
                    s.notes_known = v.is_array();
                    s.waiting_notes = serde_json::from_value(v).unwrap_or_default();
                    let mut from: Vec<String> = s.waiting_notes.iter().map(|n| n.from.clone()).filter(|f| !s.note_icons.contains_key(f)).collect();
                    from.sort(); from.dedup();
                    for f in from {
                        s.note_icons.insert(f.clone(), None);
                        s.job(move || { let b = crate::net::bytes("notes.icon", json!({ "from": f }), 8).ok().and_then(|b| crate::art::icon(&b)); ui(move |s| if let Some(i) = b { s.note_icons.insert(f, Some(Image::from_rgba8(i))); s.show_notes(); } else { s.note_icons.remove(&f); }) });
                    }
                    s.show_notes();
                }
                Err(e) => eprintln!("notifications: {e}"),
            });
        });
    }
    /// What the knob is on, and what is being read, stay that when others come or go.
    fn show_notes(&mut self) {
        let now = jiff::Timestamp::now().as_millisecond();
        let note = if !self.side.app { "Your phone isn't connected" } else if self.notes_known { "No unread notifications" } else { "To see them here, open ThingRevived on your phone and press Fix beside Notification access" };
        let rows: Vec<Notice> = self.waiting_notes.iter().map(|n| {
            let icon = self.note_icons.get(&n.from).cloned().flatten();
            Notice { app: n.app.as_str().into(), title: n.title.as_str().into(), text: n.text.as_str().into(), time: ago(now - n.at).into(), has_icon: icon.is_some(), icon: icon.unwrap_or_default() }
        }).collect();
        let keys: Vec<String> = self.waiting_notes.iter().map(|n| n.key.clone()).collect();
        let was = std::mem::replace(&mut self.note_keys, keys);
        let place = |i: i32| usize::try_from(i).ok().and_then(|i| was.get(i)).and_then(|k| self.note_keys.iter().position(|x| x == k)).map(|i| i as i32);
        self.on(|a| {
            let (sel, open) = (a.get_notice_sel(), a.get_notice_open());
            a.set_notice_note(note.into());
            if a.get_notices().row_count() != rows.len() || !a.get_notices().iter().eq(rows.iter().cloned()) { a.set_notices(ModelRc::new(VecModel::from(rows))); }
            if self.side.app { a.set_notice_count(self.note_keys.len() as i32); }
            a.set_notice_sel(place(sel).unwrap_or(sel).clamp(0, (self.note_keys.len() as i32 - 1).max(0)));
            a.set_notice_open(place(open).unwrap_or(-1));
        });
        self.settle();
    }
    /// -1 goes back to the list.
    fn read_note(&mut self, i: i32) { self.on(|a| { if i >= 0 { a.set_notice_sel(i); } a.set_notice_open(if (i as usize) < a.get_notices().row_count() { i } else { -1 }); }); }

    fn hide_note(&mut self) { self.note = None; self.on(|a| a.set_note_shown(false)); }
    /// "ringing" shows both buttons, "running" the one to hang up, and "" none of it.
    fn show_call(&self, how: &str) { let on = self.call.as_ref().is_some_and(|c| c.running); self.on(|a| { a.set_call(how.into()); a.set_on_call(on); }); }
    /// 0 declines or hangs up, 1 answers.
    fn do_call(&mut self, i: i32) {
        let Some(c) = &self.call else { return };
        let what = if c.running { "end" } else if i == 1 { "answer" } else { "decline" };
        let key = c.key.clone();
        self.show_call("");
        if let Some(l) = link::current() { self.job(move || { if let Err(e) = l.ask("call", json!({ "key": key, "do": what }), 8) { eprintln!("call: {e}"); ui(|s| s.toast("Your phone didn't allow that. Use the phone itself.")); } }); }
    }

    pub fn set_online(&mut self, on: bool) {
        self.online = on;
        self.on(|a| a.set_online(on));
        if on {
            let _ = self.poll.send(());
            self.art.hurry();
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
        if self.settings.setup_done { return if self.page() == Page::Setup && self.on(|a| a.get_step()) != Some(SetupStep::Link) { self.go(Page::Home) }; }
        if self.side.app { return self.begin_link(); }
        self.on(|a| a.set_setup_note("Waiting for the ThingRevived app on your phone. The first time, open it there once.".into()));
        self.step(SetupStep::Connecting);
    }
    /// Spotify is linked in the phone app. This asks it to start, and waits for its word.
    pub fn begin_link(&mut self) {
        if let Some(l) = link::current() { self.job(move || l.tell(json!({ "news": "link" }))); }
        self.on(|a| a.set_setup_note(if a.get_app_on() { "Waiting for your phone" } else { "Your phone app isn't connected yet" }.into()));
        self.step(SetupStep::Link);
    }
    fn skip_link(&mut self) {
        if self.side.phone.is_none() { return; }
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
        let days = self.side.days;
        let hold = "Hold it to keep what's playing";
        let button = |n: u8| match st.buttons.get(&n).and_then(|b| BUTTONS.iter().find(|x| x.0 == b)) { Some(b) => b.1.to_string(), None => st.presets.get(&n).map_or("Not set".into(), |p| p.name.clone()) };
        let mut v = vec![];
        if let Some((new, _)) = &self.update.offer { v.push(row("update", "Update", &format!("Version {new} is on your phone"), "Install".into(), "action", false)); }
        v.extend([
            if self.linked() { row("unlink", "Spotify", &format!("Approve again in {days} days"), sure("unlink", "Unlink".into()), "action", false) } else { row("link", "Spotify", "Playlists, albums and search. Optional.", "Link".into(), "action", false) },
            row("phone", "Phone", &match (&self.side.phone, self.side.app) { (None, _) => "None paired".to_string(), (Some(p), true) => p.clone(), (Some(p), false) => format!("{p}, its app isn't connected") }, sure("phone", "Forget".into()), "action", false),
            row("size", "Size", "How large everything is", SCALES[st.size.min(SCALES.len() - 1)].0.into(), "step", false),
            row("lyrics", "Lyric timing", "For every song", offset_label(st.lyrics_ms), "step", false),
            row("notes", "Pop-ups", "Choose the apps in the phone app", String::new(), "switch", st.pop_ups),
            row("town", "Weather", st.place.as_ref().map_or("Off", |p| p.name.as_str()), if st.place.is_some() { "Change".into() } else { "Choose a town".into() }, "action", false),
            row("unit", "Fahrenheit", "", String::new(), "switch", st.fahrenheit),
            row("24h", "24-hour clock", "", String::new(), "switch", st.clock_24h),
            row("saver", "Clock screen", "When nothing is playing", if st.saver_minutes == 0 { "Off".into() } else { format!("{} min", st.saver_minutes) }, "step", false),
            row("button1", "Button 1", hold, button(1), "step", false), row("button2", "Button 2", hold, button(2), "step", false),
            row("button3", "Button 3", hold, button(3), "step", false), row("button4", "Button 4", hold, button(4), "step", false),
            row("reset", "Erase and start over", "Phone, Spotify link and settings", sure("reset", "Erase".into()), "action", false),
            row("about", NAME, "GPL 3. Not made by Spotify.", format!("Version {}", env!("CARGO_PKG_VERSION")), "info", false),
        ]);
        if self.repairs { v.extend([
            row("ssh", "Login over USB", st.ssh_note(), String::new(), "switch", st.ssh),
            row("perf", "Drawing numbers", "", String::new(), "switch", self.show_perf),
            row("flash", "Flashing mode", "Restarts ready for Terbium on a computer", sure("flash", "Restart to flash".into()), "action", false),
            row("restart", "Restart", "", sure("restart", "Restart".into()), "action", false),
        ]); }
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
    fn set_bright(&mut self, v: i32) { self.settings.brightness = v.clamp(5, 100); self.settings.auto_brightness = false; self.show_quick_values(); self.later("save", 800, |s| s.settings.save()); }
    fn set_sleep(&mut self, by: i32) {
        let m = (self.sleep.map_or(0, |s| s.1) + by * 15).clamp(0, 120);
        self.sleep = (m > 0).then(|| (Instant::now() + Duration::from_secs(m as u64 * 60), m));
        self.show_quick_values();
    }

    // ---- quick settings -------------------------------------------------------------------

    fn show_quick(&mut self, open: bool) {
        self.show_quick_values();
        self.on(|a| { a.set_quick(open); a.set_quick_edit(false); if open { a.set_quick_sel(0); a.set_keyboard(false); a.set_player_sel("".into()); } });
        if !open && self.page() == Page::Settings { self.show_settings(); }
    }
    fn show_quick_values(&self) {
        let (b, auto, sleep) = (self.settings.brightness, self.settings.auto_brightness, self.sleep.map_or("Off".to_string(), |s| format!("{} min", s.0.saturating_duration_since(Instant::now()).as_secs() / 60 + 1)));
        self.on(|a| { a.set_bright(b); a.set_auto_bright(auto); a.set_sleep_label(sleep.into()); });
    }
    /// 1 automatic brightness, 2 sleep timer, 3 clock screen, 4 settings
    fn quick_do(&mut self, i: i32) {
        match i {
            1 => { self.settings.auto_brightness = !self.settings.auto_brightness; self.settings.save(); }
            2 => if self.sleep.is_some_and(|s| s.1 >= 60) { self.sleep = None; } else { self.set_sleep(1); },
            3 if self.call.as_ref().is_some_and(|c| c.running) => { self.show_quick(false); self.do_call(0); }
            3 => { self.show_quick(false); self.on(|a| a.set_sheet(Sheet::Saver)); }
            4 => { self.show_quick(false); self.go(Page::Settings); }
            _ => {}
        }
        self.show_quick_values();
    }

    // ---- the player's buttons by knob -------------------------------------------------------

    /// Hold the knob on the player: it stops being the volume for a while and goes through the buttons.
    fn long_press(&mut self) {
        if self.on(|a| a.get_lyrics_open()) == Some(true) { return; }
        self.on(|a| a.set_player_sel("play".into()));
        self.let_go();
    }
    fn let_go(&mut self) { self.later("let-go", 7000, |s| { s.on(|a| a.set_player_sel("".into())); }); }
    fn player_buttons(&self) -> Vec<&'static str> {
        ["from", "artist", "shuffle", "prev", "play", "next", "repeat", "like", "lyrics", "queue", "radio", "device", "settings"].into_iter().filter(|b| match *b { "from" => self.on(|a| a.get_source_open()) == Some(true), "artist" | "radio" => self.from_spotify(), "like" => self.on(|a| a.get_can_like()) == Some(true), "queue" => self.on(|a| a.get_can_queue()) == Some(true), "device" => self.linked(), _ => true }).collect()
    }
    fn move_on_player(&mut self, n: i32) {
        let v = self.player_buttons();
        let at = self.on(|a| a.get_player_sel().to_string()).and_then(|s| v.iter().position(|b| *b == s)).or(v.iter().position(|b| *b == "play")).unwrap_or(0) as i32;
        self.on(|a| a.set_player_sel(v[(at + n).clamp(0, v.len() as i32 - 1) as usize].into()));
        self.let_go();
    }
    fn press_on_player(&mut self) {
        let what = self.on(|a| a.get_player_sel().to_string()).unwrap_or_default();
        self.let_go();
        if matches!(what.as_str(), "lyrics" | "queue" | "device" | "settings" | "from" | "artist" | "radio") { self.on(|a| { a.set_player_sel("".into()); a.set_knob_mode(true); }); }
        match what.as_str() { "from" => self.open_source(), "artist" => self.open_artist(), "radio" => self.open_radio(), "shuffle" => self.toggle_shuffle(), "prev" => self.skip(false), "play" => self.play_pause(), "next" => self.skip(true), "repeat" => self.cycle_repeat(), "like" => self.like(), "lyrics" => self.open_lyrics(), "queue" => self.open_sheet(Sheet::Queue), "device" => self.open_sheet(Sheet::Devices), "settings" => self.go(Page::Settings), _ => {} }
    }
    fn toggle_shuffle(&mut self) { let on = !self.on(|a| a.get_shuffle()).unwrap_or(false); self.set_modes(Some(on), None) }
    fn cycle_repeat(&mut self) { let m = match self.on(|a| a.get_repeat().to_string()).unwrap_or_default().as_str() { "off" => "context", "context" => "track", _ => "off" }; self.set_modes(None, Some(m)) }
    fn open_lyrics(&mut self) { self.want_lyrics(); self.on(|a| a.set_lyrics_open(true)); self.tick(); }
    fn open_sheet(&mut self, k: Sheet) { match k { Sheet::Devices => { self.waiting = None; self.choose_device(None) } Sheet::Queue => { self.on(|a| a.set_sheet(k)); self.look_ahead() } _ => { self.on(|a| a.set_sheet(k)); } } }
    fn save_open(&mut self) {
        let on = !self.on(|a| a.get_detail_saved()).unwrap_or(false);
        self.on(|a| a.set_detail_saved(on));
        if let Some(u) = self.open.as_ref().map(|o| o.item.uri.clone()) { self.save_item(u, on); }
    }

    fn pick_setting(&mut self, i: usize, d: i32) {
        let Some(key) = self.on(|a| a.get_settings().row_data(i).map(|r| (r.key.to_string(), r.kind.to_string()))).flatten() else { return };
        self.on(|a| { if a.get_setting_sel() != i as i32 || key.1 != "step" { a.set_setting_edit(false); } a.set_setting_sel(i as i32); });
        if d == 0 && key.1 == "step" { return; }
        let by = d;
        let s = &mut self.settings;
        match key.0.as_str() {
            "link" => return self.begin_link(),
            "unlink" => if self.sure("unlink") { self.spotify.unlink(); self.cache = Cache::default(); save("library.json", &self.cache); self.sync_link(); self.toast("Spotify is unlinked"); },
            "phone" => if self.sure("phone") { if let Some(b) = &self.bt { b.forget_all(); } self.side = BtSide::default(); self.settings.setup_done = self.linked(); self.settings.save(); return self.setup_next(); },
            "lyrics" => { s.lyrics_ms = (s.lyrics_ms + by * 100).clamp(-10_000, 10_000); }
            "size" => { let n = (s.size as i32 + by).clamp(0, SCALES.len() as i32 - 1) as usize; if n != s.size { s.size = n; s.size_picked = true; self.set_size(); } }
            "update" => return self.start_update(),
            "town" => return self.begin_entry(),
            "unit" => { s.fahrenheit = !s.fahrenheit; self.refresh_weather(); }
            "24h" => { s.clock_24h = !s.clock_24h; self.show_weather(); }
            "saver" => { let v = [0, 1, 2, 5, 10, 30]; let at = v.iter().position(|x| *x == s.saver_minutes).unwrap_or(3) as i32; s.saver_minutes = v[(at + by).clamp(0, 5) as usize]; }
            "notes" => { s.pop_ups = !s.pop_ups; self.hide_note(); }
            "button1" | "button2" | "button3" | "button4" => {
                let n = key.0.as_bytes()[6] - b'0';
                let at = s.buttons.get(&n).and_then(|b| BUTTONS.iter().position(|x| x.0 == b)).map_or(0, |i| i as i32 + 1);
                match (at + by).rem_euclid(BUTTONS.len() as i32 + 1) { 0 => { s.buttons.remove(&n); } i => { s.buttons.insert(n, BUTTONS[i as usize - 1].0.into()); } }
            }
            "perf" => { self.show_perf = !self.show_perf; let on = self.show_perf; perf::take(); self.on(|a| a.set_perf_on(on)); }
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

    /// Tells the screen how large a unit is, and has every cover made to fit.
    #[cfg(feature = "shots")]
    pub fn refill(&mut self) { self.show_home(); }
    /// For the tour: rows that are long enough to go through, whatever is there. They only stand on the screen.
    pub fn tour_shelves(&mut self, on: bool) {
        if !on { return self.show_home(); }
        self.on(|a| {
            let old: Vec<Shelf> = a.get_shelves().iter().collect();
            let cards: Vec<crate::Card> = old.iter().flat_map(|s| s.cards.iter().collect::<Vec<_>>()).collect();
            if cards.is_empty() { return; }
            let v: Vec<Shelf> = (0..5).map(|i| Shelf { title: old.get(i).map_or("Played lately".into(), |s| s.title.clone()), cards: ModelRc::new(VecModel::from(cards.iter().cycle().skip(i * 3).take(20).cloned().collect::<Vec<_>>())) }).collect();
            a.set_shelves(ModelRc::new(VecModel::from(v)));
        });
        self.shelves = (0..5).map(|_| (vec![], 0)).collect();
    }
    pub fn tour_queue(&mut self) {
        self.on(|a| {
            let one = crate::Track { uri: "".into(), title: a.get_title(), artist: a.get_artist(), time: "3:20".into(), art: a.get_cover_small(), has_art: a.get_has_cover(), current: false };
            a.set_queue(ModelRc::new(VecModel::from((1..=40).map(|i| crate::Track { title: format!("{} {i}", one.title).into(), ..one.clone() }).collect::<Vec<_>>())));
            a.set_queue_count(40);
        });
    }
    /// For the tour, which looks at every size. It isn't kept.
    pub fn try_size(&mut self, n: usize) { self.settings.size = n; self.set_size(); }
    /// For the tests: another size while a cover is still on its way.
    #[cfg(feature = "shots")]
    pub fn try_size_early(&mut self, n: usize) {
        let was = self.shown_art.clone();
        if let Some(i) = self.cache.albums.iter().rev().find(|i| !i.art.is_empty() && i.art != was) { let u = i.art.clone(); self.on(|a| a.set_has_cover(false)); self.show_cover(u); }
        self.try_size(n);
    }
    fn set_size(&mut self) {
        models::set_size(self.settings.size);
        let Some(w) = self.window.upgrade() else { return };
        let ((width, height), (columns, column), k) = (models::window(), models::grid(), models::scale());
        let t = Theme::get(&w);
        t.set_w(width); t.set_h(height);
        t.set_knob(models::KNOB / k); t.set_below(models::BELOW / k);
        t.set_cover(cover()); t.set_columns(columns as i32); t.set_column(column);
        use slint::platform::WindowEvent;
        let _ = w.window().dispatch_event_with_result(WindowEvent::ScaleFactorChanged { scale_factor: k });
        let _ = w.window().dispatch_event_with_result(WindowEvent::Resized { size: slint::LogicalSize::new(width, height) });
        // every picture is made for one size
        let art = std::mem::take(&mut self.shown_art);
        if !art.is_empty() { self.show_cover(art); }
        self.show_home();
        let t = self.tab();
        if t < 3 { self.show_tab(t); }
        self.show_playing();
    }

    // ---- updates --------------------------------------------------------------------------

    /// The phone app says which version of the Car Thing's system it carries.
    fn offered(&mut self, v: &Value) {
        let new = v["version"].as_str().unwrap_or("");
        let first = self.update.offer.is_none();
        self.update.offer = (update::newer(new, update::RUNNING) && v["layout"].as_u64() == Some(update::LAYOUT as u64)).then(|| (new.to_string(), v["size"].as_u64().unwrap_or(0)));
        if first && self.update.offer.is_some() && !self.update.running { self.toast(&format!("Version {new} is ready in Settings")); }
    }
    fn start_update(&mut self) {
        let Some((version, size)) = self.update.offer.clone() else { return };
        if self.update.running { return; }
        self.update.running = true;
        self.put_away();
        self.on(|a| { a.set_quick(false); a.set_sheet(Sheet::None); a.set_player_open(false); a.set_update("running".into()); a.set_update_part(0.0); a.set_update_note("Getting it from your phone. Music goes on. Press Back to stop.".into()); });
        STOP.store(false, Ordering::Relaxed);
        std::thread::Builder::new().name("update".into()).spawn(move || {
            // most of the time goes into bringing it over
            let r = update::fetch(&version, size, &|| STOP.load(Ordering::Relaxed), &|p| ui(move |s| { s.on(|a| a.set_update_part(p * 0.7)); }));
            ui(move |s| match r {
                Ok(()) => { s.update.installing = true; update::begin(); s.timers.entry("update").or_default().start(TimerMode::Repeated, Duration::from_millis(500), || with(State::follow_update)); }
                Err(e) => { eprintln!("update: {e}"); s.end_update(if e.kind() == std::io::ErrorKind::Interrupted { "The update was stopped" } else { "The update didn't arrive. Try again." }); }
            });
        }).ok();
    }
    fn follow_update(&mut self) {
        let Some((part, what)) = update::progress() else { return };
        if part < 0.0 { return self.end_update(&format!("Not updated: {what}")); }
        self.on(|a| { a.set_update_part(0.7 + 0.3 * part); a.set_update_note(format!("{what}. Keep it plugged in.").into()); });
    }
    fn end_update(&mut self, say: &str) {
        self.timers.remove("update");
        (self.update.running, self.update.installing) = (false, false);
        self.on(|a| a.set_update("".into()));
        self.toast(say);
        if self.page() == Page::Settings { self.show_settings(); }
    }

    #[cfg(feature = "shots")]
    pub fn sim(&mut self, e: BtEvent) { self.on_bt(e) }
    #[cfg(feature = "bench")]
    pub fn live_in(&mut self, p: crate::settings::Place) { self.settings.place = Some(p); self.refresh_weather(); }
    pub fn touched(&mut self) { self.touched = Instant::now(); }
    #[cfg(feature = "shots")]
    pub fn idle(&mut self, secs: u64) { self.touched = Instant::now() - Duration::from_secs(secs); }
}

static STOP: AtomicBool = AtomicBool::new(false);
const BUTTONS: [(&str, &str); 10] = [("home", "Home"), ("library", "Library"), ("search", "Search"), ("weather", "Weather"), ("lyrics", "Lyrics"), ("like", "Like the song"), ("shuffle", "Shuffle"), ("next", "Next song"), ("previous", "Previous song"), ("clock", "Clock screen")];
pub fn start(w: &MainWindow, bluetooth: bool) {
    let settings = Settings::load();
    let spotify = Spotify::new(settings.phone_linked);
    models::set_size(settings.size);
    let art = Art::new();
    let (poll, polls) = channel::<()>();
    let pace = Arc::new(AtomicU64::new(4000));
    let polling = Arc::new(AtomicBool::new(false));

    {   // one thread asks Spotify what is playing, as often as `pace` says
        let (sp, pace) = (spotify.clone(), pace.clone());
        std::thread::Builder::new().name("poll".into()).spawn(move || loop {
            let _ = polls.recv_timeout(Duration::from_millis(pace.load(Ordering::Relaxed)));
            while polls.try_recv().is_ok() {}
            if !sp.linked() || crate::link::current().is_none() { std::thread::sleep(Duration::from_millis(500)); continue; }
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
    app.set_page(if done { Page::Home } else { Page::Setup });
    app.set_setup_note("Starting Bluetooth".into());
    app.set_lyrics_note("Lyrics appear when your phone is playing".into());
    let state = State {
        window: w.as_weak(), spotify, settings, bt, pool: workers(3, "work"), orders: workers(1, "orders"), poll, pace, polling,
        side: BtSide::default(), sp: Playback::default(), sp_clock: Clock::default(), hold: None, told: None, shown_song: String::new(), shown_art: String::new(), online: false,
        cache: load("library.json"), heard: load("heard.json"), tabs: Default::default(), grid: Grid::new(&art, vec![]), liked: Songs::new(&art, true, vec![], ""), liked_next: None, liked_loaded: false,
        songs: Songs::new(&art, false, vec![], ""), queue: Songs::new(&art, true, vec![], ""), open: None, trail: vec![], generation: 0, results: vec![], places: vec![], entry: false, devices: vec![], waiting: None,
        lyrics: None, lyrics_key: String::new(), lyrics_busy: false, lyrics_none: false, lyrics_tries: 0, lyrics_turn: Default::default(), lyrics_work: workers(2, "lyrics"), call: None, note: None, before: vec![], like: vec![], own: None, names: HashMap::new(), silent: None, waiting_notes: vec![], note_icons: HashMap::new(), note_keys: vec![], notes_known: false, keys: Keys::default(), caps: vec![], typed: false, cursor: 0, way: vec![], gliding: false, words: None, guesses: vec![], last_word: None, touched_shelf: None, widths: vec![], in_view: HashMap::new(), found: load("found.json"), repairs: false, show_perf: false, update: Default::default(), confirm: None, held: None, top_down: None, touched: Instant::now(), sleep: None, log_perf: std::env::var_os("THINGREVIVED_LOG_FRAMES").is_some(), shelves: vec![], top_shelf: 0, screen: device::Screen::default(), weather: Weather::default(), pressed: false, again: HashMap::new(), timers: HashMap::new(), art,
    };
    let (a, b) = (w.as_weak(), w.as_weak());
    finger::home(
        move |at| a.upgrade().is_some_and(|w| {
            let (a, (_, h)) = (App::get(&w), models::window());
            let covered = a.get_player_open() || a.get_quick() || a.get_sheet() != Sheet::None || !a.get_update().is_empty();
            let top = if a.get_note_shown() || !a.get_call().is_empty() { 80.0 } else { 36.0 };
            a.get_page() == Page::Home && !covered && at.x > 60.0 && at.y > top && at.y < h - 64.0
        }),
        move |on| if let Some(w) = b.upgrade() { App::get(&w).set_across(on); },
    );
    device::Screen::prepare();
    STATE.with(|s| *s.borrow_mut() = Some(state));
    wire(&app);
    with(|s| {
        s.set_size();
        s.show_clock();
        match update::outcome() {
            Some((v, true)) => s.later("updated", 3000, move |s| s.toast(&format!("Updated to version {v}"))),
            Some((v, false)) => s.later("updated", 3000, move |s| s.toast(&format!("Version {v} didn't start, so this is {} again", update::RUNNING))),
            None => {}
        }
        let mut every = |name, ms, f: fn(&mut State)| s.timers.entry(name).or_default().start(TimerMode::Repeated, Duration::from_millis(ms), move || with(f));
        every("tick", 100, State::tick);
        every("second", 1000, State::second);
        every("light", 200, State::light);
        every("weather", 20 * 60_000, State::refresh_weather);
        every("library", 10 * 60_000, State::refresh_library);
    });
}

/// How far Home is scrolled: cards sideways, all shelves together, and shelves down.
#[cfg(feature = "shots")]
pub fn seen() -> (usize, usize) { STATE.with(|s| s.borrow().as_ref().map_or((0, 0), |s| (s.shelves.iter().map(|x| x.1).sum(), s.top_shelf))) }

#[cfg(feature = "shots")]
pub fn first_card(shelf: usize) -> usize { STATE.with(|s| s.borrow().as_ref().and_then(|s| s.shelves.get(shelf).map(|x| x.1)).unwrap_or(0)) }
#[cfg(feature = "shots")]
pub fn has_words() -> bool { STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.words.is_some())) }
#[cfg(feature = "shots")]
pub fn widths() -> Vec<f32> { STATE.with(|s| s.borrow().as_ref().map(|s| s.widths.clone()).unwrap_or_default()) }

fn touch(f: impl FnOnce(&mut State)) { if !finger::void() { touched(f); } }
fn touched(f: impl FnOnce(&mut State)) { with(|s| { s.touched = Instant::now(); perf::input(); f(s) }) }

fn wire(a: &App) {
    a.on_go(|p| touch(|s| s.go(p)));
    a.on_open_card(|u| touch(|s| s.open_uri(&u)));
    a.on_look(|i, n| with(|s| { if let Some(x) = s.shelves.get_mut(i as usize) { x.1 = n as usize; } s.touched_shelf = Some(i); s.look() }));
    a.on_look_down(|i| with(|s| { s.top_shelf = i as usize; s.look() }));
    a.on_play_pause(|| touch(State::play_pause));
    a.on_next(|| touch(|s| s.skip(true)));
    a.on_prev(|| touch(|s| s.skip(false)));
    a.on_toggle_shuffle(|| touch(State::toggle_shuffle));
    a.on_cycle_repeat(|| touch(State::cycle_repeat));
    a.on_toggle_like(|| touch(State::like));
    a.on_seek(|p| touch(|s| s.seek(p)));
    a.on_open_lyrics(|| touch(State::open_lyrics));
    a.on_open_source(|| touch(State::open_source));
    a.on_open_artist(|| touch(State::open_artist));
    a.on_open_radio(|| touch(State::open_radio));
    a.on_pick_person(|i| touch(|s| s.pick_person(i.max(0) as usize)));
    a.on_open_sheet(|k| touch(|s| s.open_sheet(k)));
    a.on_back(|| touch(State::back));
    a.on_play_context(|sh| touch(|s| s.play_open(sh)));
    a.on_play_track(|i| touch(|s| s.play_track(i.max(0) as usize)));
    a.on_play_queue(|i| touch(|s| s.play_queue(i.max(0) as usize)));
    a.on_save_detail(|| touch(State::save_open));
    a.on_pick_tab(|t| touch(|s| s.show_tab(t as usize)));
    a.on_near_end(|| with(|s| { let t = s.tab(); if t < 3 && s.tabs[t].loaded { s.load_tab(t) } }));
    a.on_tracks_near_end(|| with(|s| if s.page() == Page::Library { s.load_liked(false) } else { s.more_songs(false) }));
    a.on_pick_device(|d| touch(|s| s.pick_device(d.into())));
    a.on_pick_setting(|i, d| touch(|s| s.pick_setting(i as usize, d)));
    a.on_key_touch(|w, x, y| { let w = if finger::void() { 3 } else { w }; touched(|s| s.key_touch(w, x, y)) });
    a.on_guess(|i| touch(|s| s.guess(i.max(0) as usize)));
    a.on_cut(|s, n| s.chars().take(n.max(0) as usize).collect::<String>().into());
    a.on_measured(|i, w| with(|s| { let i = i.max(0) as usize; if s.widths.len() <= i { s.widths.resize(i + 1, f32::MAX); } s.widths[i] = w; }));
    a.on_cursor_to(|x| touch(|s| s.cursor_to(x)));
    a.on_scrolled(|| touch(|s| { s.on(|a| a.set_knob_mode(false)); if s.on(|a| a.get_keyboard()) == Some(true) { s.put_away(); } }));
    a.on_in_view(|k, first, fit| with(|s| { s.in_view.insert(k.to_string(), (first, fit)); }));
    a.on_point(|i| touch(|s| s.point(i)));
    a.on_clear_query(|| touch(|s| { s.typed_text(String::new(), 0); if s.on(|a| a.get_keyboard()) != Some(true) { s.type_here(); } }));
    a.on_about_held(|| touch(|s| { s.repairs = !s.repairs; s.show_settings(); }));
    a.on_type_here(|| touch(State::type_here));
    a.on_quick_open(|on| touch(|s| s.show_quick(on)));
    a.on_quick_bright(|v| touch(|s| s.set_bright(v)));
    a.on_quick_do(|i| touch(|s| s.quick_do(i)));
    a.on_choose_town(|| touch(State::begin_entry));
    a.on_seek_line(|i| touch(|s| {
        let Some(ms) = s.lyrics.as_ref().and_then(|l| l.lines.get(i as usize)).map(|l| (l.0 as i64 - s.settings.lyrics_ms as i64).max(0)) else { return };
        if s.from_spotify() && s.sp_clock.length > 0 { let p = ms as f32 / s.sp_clock.length as f32; s.seek(p.min(1.0)); let c = s.side.clock; s.side.clock.set(ms as u32, c.length, c.playing); s.tick(); }
    }));
    a.on_confirm_pin(|y| touch(|s| s.confirm_pin(y)));
    a.on_show_bluetooth(|| touch(|s| { if let Some(b) = &s.bt { b.discoverable(true); } s.step(SetupStep::Bluetooth) }));
    a.on_do_call(|i| touch(|s| s.do_call(i)));
    a.on_hide_note(|| touch(State::hide_note));
    a.on_read_notice(|i| touch(|s| s.read_note(i)));
    a.on_skip_link(|| touch(State::skip_link));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_notification_says_how_old_it_is() {
        let m = 60_000;
        for (ms, says) in [(-5000, "now"), (59_999, "now"), (m, "1 min"), (59 * m, "59 min"), (60 * m, "1 hr"), (23 * 60 * m, "23 hr"), (24 * 60 * m, "yesterday"), (48 * 60 * m, "2 days")] { assert_eq!(ago(ms), says); }
    }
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
}
