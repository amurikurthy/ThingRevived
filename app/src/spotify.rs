//! Spotify, as the phone app brings it. The questions and the shapes of the answers are also in
//! phone/core, in Spotify.java.
use crate::link::{self, Trouble};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Error { Gone, Unlinked, NoDevice, Forbidden, Missing, Busy(u64), Other(String) }
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Error::Gone => "Your phone isn't connected",
            Error::Unlinked => "Link Spotify again in the phone app",
            Error::NoDevice => "Pick a device to play on",
            Error::Forbidden => "Spotify doesn't allow that right now",
            Error::Missing => "Spotify doesn't share that with apps",
            Error::Busy(_) => "Spotify asked for a short break",
            Error::Other(_) => "Couldn't reach Spotify",
        })
    }
}
pub type Res<T> = Result<T, Error>;

/// Anything with a cover that can be opened or played.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item { pub uri: String, pub title: String, pub sub: String, pub art: String, pub art_small: String }
impl Item {
    pub fn kind(&self) -> &str { self.uri.split(':').nth(1).unwrap_or("") }
    pub fn id(&self) -> &str { self.uri.rsplit(':').next().unwrap_or("") }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song { pub uri: String, pub title: String, pub artist: String, pub album: String, pub ms: u32, pub art: String, pub art_small: String, pub artists: Vec<Who>, pub album_uri: String }
/// An artist, by address and name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Who { pub uri: String, pub title: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playback {
    pub song: Option<Song>, pub playing: bool, pub progress: u32, pub shuffle: bool, pub repeat: String,
    pub device: Option<Device>, pub context: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device { pub id: String, pub name: String, pub kind: String, pub active: bool, pub volume: i32, pub can_volume: bool }
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Paged<T> { pub items: Vec<T>, pub next: Option<String> }

/// The phone app answers in the shapes above. Only for worker threads.
fn ask<T: DeserializeOwned>(what: &str, with: Value) -> Res<T> {
    let l = link::current().ok_or(Error::Gone)?;
    match l.ask(what, with, 24) {
        Ok(mut m) => serde_json::from_value(m.head["value"].take()).map_err(|e| Error::Other(format!("{what}: {e}"))),
        Err(Trouble::Refused { code, wait, text }) => Err(match code.as_str() { "unlinked" => Error::Unlinked, "nodevice" => Error::NoDevice, "forbidden" => Error::Forbidden, "missing" => Error::Missing, "busy" => Error::Busy(wait), _ => Error::Other(if text.is_empty() { code } else { text }) }),
        Err(Trouble::Gone) => Err(Error::Gone),
        Err(t) => Err(Error::Other(t.to_string())),
    }
}

/// Whether Spotify is linked, as the phone app last said. The app holds the link and does the asking.
#[derive(Clone)]
pub struct Spotify(Arc<AtomicBool>);

impl Spotify {
    pub fn new(linked: bool) -> Self { Self(Arc::new(AtomicBool::new(linked))) }
    pub fn linked(&self) -> bool { self.0.load(Ordering::Relaxed) }
    pub fn set_linked(&self, on: bool) { self.0.store(on, Ordering::Relaxed); }
    pub fn unlink(&self) { if let Some(l) = link::current() { l.tell(json!({ "news": "unlink" })); } self.set_linked(false); }

    // --- now playing ---
    pub fn now(&self) -> Res<Playback> { ask("now", json!({})) }
    pub fn devices(&self) -> Res<Vec<Device>> { ask("devices", json!({})) }
    pub fn queue(&self) -> Res<Vec<Song>> { ask("queue", json!({})) }
    pub fn pause(&self) -> Res<()> { ask("pause", json!({})) }
    pub fn resume(&self) -> Res<()> { ask("resume", json!({})) }
    pub fn next(&self) -> Res<()> { ask("next", json!({})) }
    pub fn previous(&self) -> Res<()> { ask("previous", json!({})) }
    pub fn seek(&self, ms: u32) -> Res<()> { ask("seek", json!({ "ms": ms })) }
    pub fn shuffle(&self, on: bool) -> Res<()> { ask("shuffle", json!({ "on": on })) }
    pub fn repeat(&self, m: &str) -> Res<()> { ask("repeat", json!({ "mode": m })) }
    pub fn volume(&self, v: i32) -> Res<()> { ask("volume", json!({ "to": v })) }
    pub fn transfer(&self, id: &str, play: bool) -> Res<()> { ask("transfer", json!({ "id": id, "play": play })) }
    /// Plays on the active device, or wakes `fallback` when nothing is active.
    pub fn play(&self, body: Value, fallback: &str) -> Res<()> { ask("play", json!({ "body": body, "device": fallback })) }

    // --- library. `next` continues an earlier page ---
    pub fn save(&self, uri: &str, on: bool) -> Res<()> { ask("save", json!({ "uri": uri, "on": on })) }
    pub fn saved(&self, uri: &str) -> Res<bool> { ask("saved", json!({ "uri": uri })) }
    pub fn playlists(&self, next: Option<&str>) -> Res<Paged<Item>> { ask("library.playlists", json!({ "next": next })) }
    pub fn albums(&self, next: Option<&str>) -> Res<Paged<Item>> { ask("library.albums", json!({ "next": next })) }
    pub fn artists(&self, next: Option<&str>) -> Res<Paged<Item>> { ask("library.artists", json!({ "next": next })) }
    pub fn liked(&self, next: Option<&str>) -> Res<Paged<Song>> { ask("library.liked", json!({ "next": next })) }
    pub fn top_artists(&self) -> Res<Vec<Item>> { ask("library.top", json!({})) }
    pub fn artist_songs(&self, uri: &str, name: &str) -> Res<Vec<Song>> { ask("artist.songs", json!({ "uri": uri, "title": name })) }
    /// What people put beside the song's artist in their playlists, and more of its artists.
    pub fn like(&self, song: &Song) -> Res<Vec<Song>> { ask("song.like", json!({ "song": song })) }
    pub fn artist_albums(&self, id: &str) -> Res<Vec<Item>> { ask("artist.albums", json!({ "id": id })) }
    /// What was playing lately, as things you can press: the playlist or album, else the song's album.
    pub fn recent(&self) -> Res<Vec<Item>> { ask("library.recent", json!({})) }
    pub fn open(&self, uri: &str) -> Res<Item> { ask("open", json!({ "uri": uri })) }
    pub fn songs(&self, of: &Item, next: Option<&str>) -> Res<Paged<Song>> { ask("songs", json!({ "of": of, "next": next })) }
    pub fn search(&self, q: &str) -> Res<Vec<Item>> { ask("search", json!({ "query": q })) }
}
