//! Spotify Web API client. Only endpoints open to a personal-tier app are used.
pub mod auth;

use crate::link::{self, Trouble};
use crate::net;
use auth::{Access, Link, TokenError};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, PartialEq)]
pub enum Error { Unlinked, NoDevice, Forbidden, Missing, Busy(u64), Other(String) }
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Error::Unlinked => "Link Spotify again in Settings",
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
pub struct Song { pub uri: String, pub title: String, pub artist: String, pub album: String, pub ms: u32, pub art: String, pub art_small: String }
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
pub struct Paged<T> { pub items: Vec<T>, pub total: usize, pub next: Option<String> }

fn s(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }

/// Spotify lists pictures widest first; take the smallest that still covers `px`.
pub fn picture(images: &Value, px: i64) -> String {
    let Some(a) = images.as_array() else { return String::new() };
    let fits = a.iter().rev().find(|i| i["width"].as_i64().unwrap_or(640) >= px);
    fits.or(a.first()).map_or(String::new(), |i| s(&i["url"]))
}
fn names(v: &Value) -> String { v.as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ") }

pub fn item(v: &Value) -> Option<Item> {
    let uri = v["uri"].as_str()?.to_string();
    let sub = match v["type"].as_str()? {
        "album" => names(&v["artists"]),
        "artist" => "Artist".into(),
        "playlist" => { let o = s(&v["owner"]["display_name"]); if o.is_empty() { "Playlist".into() } else { o } }
        "track" => format!("Song, {}", names(&v["artists"])),
        _ => return None,
    };
    let img = if v["type"] == "track" { &v["album"]["images"] } else { &v["images"] };
    Some(Item { uri, title: s(&v["name"]), sub, art: picture(img, 148), art_small: picture(img, 48) })
}
pub fn song(v: &Value) -> Option<Song> {
    let uri = v["uri"].as_str()?.to_string();
    let episode = v["type"] == "episode";
    let img = if episode { &v["images"] } else { &v["album"]["images"] };
    Some(Song {
        uri, title: s(&v["name"]), artist: if episode { s(&v["show"]["name"]) } else { names(&v["artists"]) }, album: s(&v["album"]["name"]),
        ms: v["duration_ms"].as_u64().unwrap_or(0) as u32, art: picture(img, 320), art_small: picture(img, 48),
    })
}
fn device(v: &Value) -> Option<Device> {
    Some(Device { id: s(&v["id"]), name: v["name"].as_str()?.into(), kind: s(&v["type"]), active: v["is_active"] == true, volume: v["volume_percent"].as_i64().unwrap_or(0) as i32, can_volume: v["supports_volume"].as_bool().unwrap_or(true) })
}
pub fn playback(v: &Value) -> Playback {
    Playback {
        song: song(&v["item"]), playing: v["is_playing"] == true, progress: v["progress_ms"].as_u64().unwrap_or(0) as u32,
        shuffle: v["shuffle_state"] == true, repeat: v["repeat_state"].as_str().unwrap_or("off").into(), device: device(&v["device"]), context: s(&v["context"]["uri"]),
    }
}

/// The phone app does the asking when it is there. It answers in the shapes above.
fn phone<T: DeserializeOwned>(what: &str, with: Value) -> Option<Res<T>> {
    let l = link::current()?;
    Some(match l.ask(what, with, 24) {
        Ok(mut m) => serde_json::from_value(m.head["value"].take()).map_err(|e| Error::Other(format!("{what}: {e}"))),
        Err(Trouble::Refused { code, wait, text }) => Err(match code.as_str() { "unlinked" => Error::Unlinked, "nodevice" => Error::NoDevice, "forbidden" => Error::Forbidden, "missing" => Error::Missing, "busy" => Error::Busy(wait), _ => Error::Other(if text.is_empty() { code } else { text }) }),
        Err(t) => Err(Error::Other(t.to_string())),
    })
}
macro_rules! phone { ($what:expr) => { phone!($what, json!({})) }; ($what:expr, $with:expr) => { if let Some(r) = phone($what, $with) { return r; } }; }

struct Session { by_phone: bool, link: Link, access: Option<Access>, hold_until: Option<Instant> }

#[derive(Clone)]
pub struct Spotify(Arc<Mutex<Session>>);

impl Spotify {
    pub fn new(link: Link, by_phone: bool) -> Self { Self(Arc::new(Mutex::new(Session { by_phone, link, access: None, hold_until: None }))) }
    /// Linked in the phone app, or here. While the app is there, only what it says counts.
    pub fn linked(&self) -> bool { let g = self.0.lock().unwrap(); g.by_phone || (link::current().is_none() && g.link.linked()) }
    pub fn by_phone(&self) -> bool { self.0.lock().unwrap().by_phone }
    pub fn set_by_phone(&self, on: bool) { self.0.lock().unwrap().by_phone = on; }
    pub fn link(&self) -> Link { self.0.lock().unwrap().link.clone() }
    pub fn set_link(&self, l: Link) { let mut g = self.0.lock().unwrap(); g.link = l; g.access = None; g.hold_until = None; }
    pub fn unlink(&self) { if let Some(l) = link::current() { l.tell(json!({ "news": "unlink" })); } let mut g = self.0.lock().unwrap(); g.by_phone = false; g.link.refresh.clear(); g.access = None; g.link.write(); }

    fn token(&self) -> Res<String> {
        let mut g = self.0.lock().unwrap();
        if !g.link.linked() { return Err(Error::Unlinked); }
        if let Some(t) = g.hold_until { if t > Instant::now() { return Err(Error::Busy((t - Instant::now()).as_secs() + 1)); } }
        if let Some(a) = &g.access { if a.until > SystemTime::now() { return Ok(a.token.clone()); } }
        // held while refreshing, so parallel callers wait for one refresh instead of racing
        match auth::refresh(&mut g.link) {
            Ok(a) => { let t = a.token.clone(); g.access = Some(a); Ok(t) }
            Err(TokenError::Expired) => { g.link.refresh.clear(); g.link.write(); Err(Error::Unlinked) }
            Err(TokenError::Other(e)) => Err(Error::Other(e)),
        }
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Res<Value> {
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{path}", net::base("THINGREVIVED_API", "https://api.spotify.com/v1")) };
        for attempt in 0..2 {
            let auth = format!("Bearer {}", self.token()?);
            let a = net::agent();
            let r = match (method, &body) {
                ("GET", _) => a.get(&url).header("Authorization", &auth).call(),
                ("DELETE", _) => a.delete(&url).header("Authorization", &auth).call(),
                (m, b) => {
                    let q = if m == "PUT" { a.put(&url) } else { a.post(&url) };
                    let t = b.as_ref().map(Value::to_string).unwrap_or_default();
                    q.header("Authorization", &auth).header("Content-Type", "application/json").send(t.as_str())
                }
            };
            let mut r = r.map_err(|e| Error::Other(e.to_string()))?;
            let code = r.status().as_u16();
            if code == 401 && attempt == 0 { self.0.lock().unwrap().access = None; continue; }
            if code == 429 {
                let w = r.headers().get("Retry-After").and_then(|h| h.to_str().ok()).and_then(|h| h.parse().ok()).unwrap_or(5u64);
                self.0.lock().unwrap().hold_until = Some(Instant::now() + Duration::from_secs(w.min(3600)));
                return Err(Error::Busy(w));
            }
            if code == 204 { return Ok(Value::Null); }
            let text = r.body_mut().with_config().limit(6 << 20).read_to_string().map_err(|e| Error::Other(e.to_string()))?;
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            return match code {
                200..=299 => Ok(v),
                404 if v["error"]["reason"] == "NO_ACTIVE_DEVICE" => Err(Error::NoDevice),
                404 if path.starts_with("/me/player") => Err(Error::NoDevice),
                404 => Err(Error::Missing),
                403 => Err(Error::Forbidden),
                _ => Err(Error::Other(format!("status {code}"))),
            };
        }
        Err(Error::Unlinked)
    }
    fn get(&self, p: &str) -> Res<Value> { self.call("GET", p, None) }

    // --- now playing ---
    pub fn now(&self) -> Res<Playback> { phone!("now"); let v = self.get("/me/player?additional_types=track,episode")?; Ok(if v.is_null() { Playback::default() } else { playback(&v) }) }
    pub fn devices(&self) -> Res<Vec<Device>> { phone!("devices"); Ok(self.get("/me/player/devices")?["devices"].as_array().into_iter().flatten().filter_map(device).filter(|d| !d.id.is_empty()).collect()) }
    pub fn queue(&self) -> Res<Vec<Song>> { phone!("queue"); Ok(self.get("/me/player/queue")?["queue"].as_array().into_iter().flatten().filter_map(song).collect()) }
    pub fn pause(&self) -> Res<()> { phone!("pause"); self.call("PUT", "/me/player/pause", None).map(drop) }
    pub fn resume(&self) -> Res<()> { phone!("resume"); self.call("PUT", "/me/player/play", None).map(drop) }
    pub fn next(&self) -> Res<()> { phone!("next"); self.call("POST", "/me/player/next", None).map(drop) }
    pub fn previous(&self) -> Res<()> { phone!("previous"); self.call("POST", "/me/player/previous", None).map(drop) }
    pub fn seek(&self, ms: u32) -> Res<()> { phone!("seek", json!({ "ms": ms })); self.call("PUT", &format!("/me/player/seek?position_ms={ms}"), None).map(drop) }
    pub fn shuffle(&self, on: bool) -> Res<()> { phone!("shuffle", json!({ "on": on })); self.call("PUT", &format!("/me/player/shuffle?state={on}"), None).map(drop) }
    pub fn repeat(&self, m: &str) -> Res<()> { phone!("repeat", json!({ "mode": m })); self.call("PUT", &format!("/me/player/repeat?state={m}"), None).map(drop) }
    pub fn volume(&self, v: i32) -> Res<()> { phone!("volume", json!({ "to": v })); self.call("PUT", &format!("/me/player/volume?volume_percent={}", v.clamp(0, 100)), None).map(drop) }
    pub fn transfer(&self, id: &str, play: bool) -> Res<()> { phone!("transfer", json!({ "id": id, "play": play })); self.call("PUT", "/me/player", Some(json!({"device_ids": [id], "play": play}))).map(drop) }

    /// Plays on the active device, or wakes `fallback` when nothing is active.
    pub fn play(&self, body: Value, fallback: &str) -> Res<()> { phone!("play", json!({ "body": body, "device": fallback }));
        match self.call("PUT", "/me/player/play", Some(body.clone())) {
            Err(Error::NoDevice) if !fallback.is_empty() => self.call("PUT", &format!("/me/player/play?device_id={}", net::encode(fallback)), Some(body)).map(drop),
            r => r.map(drop),
        }
    }

    // --- library ---
    pub fn save(&self, uri: &str, on: bool) -> Res<()> { phone!("save", json!({ "uri": uri, "on": on })); self.call(if on { "PUT" } else { "DELETE" }, &format!("/me/library?uris={}", net::encode(uri)), None).map(drop) }
    pub fn saved(&self, uri: &str) -> Res<bool> { phone!("saved", json!({ "uri": uri })); Ok(self.get(&format!("/me/library/contains?uris={}", net::encode(uri)))?[0] == true) }

    fn paged<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Paged<T> {
        Paged { items: v["items"].as_array().into_iter().flatten().filter_map(f).collect(), total: v["total"].as_u64().unwrap_or(0) as usize, next: v["next"].as_str().map(String::from) }
    }
    /// `next` continues an earlier page; it is only followed on Spotify's own API host.
    fn at(&self, first: &str, next: Option<&str>) -> Res<Value> {
        let base = net::base("THINGREVIVED_API", "https://api.spotify.com/v1");
        self.get(match next { Some(n) if n.starts_with(&base) => &n[base.len()..], _ => first })
    }
    pub fn playlists(&self, next: Option<&str>) -> Res<Paged<Item>> { phone!("library.playlists", json!({ "next": next })); Ok(Self::paged(&self.at("/me/playlists?limit=50", next)?, item)) }
    pub fn albums(&self, next: Option<&str>) -> Res<Paged<Item>> { phone!("library.albums", json!({ "next": next })); Ok(Self::paged(&self.at("/me/albums?limit=50", next)?, |x| item(&x["album"]))) }
    pub fn artists(&self, next: Option<&str>) -> Res<Paged<Item>> { phone!("library.artists", json!({ "next": next })); Ok(Self::paged(&self.at("/me/following?type=artist&limit=50", next)?["artists"], item)) }
    pub fn liked(&self, next: Option<&str>) -> Res<Paged<Song>> { phone!("library.liked", json!({ "next": next })); Ok(Self::paged(&self.at("/me/tracks?limit=50", next)?, |x| song(&x["track"]))) }
    pub fn top_artists(&self) -> Res<Vec<Item>> { phone!("library.top"); Ok(Self::paged(&self.get("/me/top/artists?limit=20&time_range=short_term")?, item).items) }
    pub fn artist_albums(&self, id: &str) -> Res<Vec<Item>> { phone!("artist.albums", json!({ "id": id })); Ok(Self::paged(&self.get(&format!("/artists/{id}/albums?include_groups=album,single&limit=10"))?, item).items) }

    /// What was playing lately, as things you can press: the playlist or album, else the song's album.
    pub fn recent(&self) -> Res<Vec<Item>> { phone!("library.recent");
        let v = self.get("/me/player/recently-played?limit=50")?;
        let mut out: Vec<Item> = Vec::new();
        for x in v["items"].as_array().into_iter().flatten() {
            let album = &x["track"]["album"];
            let Some(mut i) = item(album) else { continue };
            let ctx = s(&x["context"]["uri"]);
            if ctx.starts_with("spotify:playlist:") { i.uri = ctx; i.title.clear(); }
            if !out.iter().any(|o| o.uri == i.uri) { out.push(i); }
        }
        // recently-played names only the playlist's address, so look the few names up
        for i in out.iter_mut().filter(|i| i.title.is_empty()).take(6) {
            if let Ok(p) = self.get(&format!("/playlists/{}?fields=uri,type,name,images,owner(display_name)", i.id().to_owned())) { if let Some(n) = item(&p) { *i = n; } }
        }
        out.retain(|i| !i.title.is_empty());
        Ok(out)
    }

    pub fn open(&self, uri: &str) -> Res<Item> { phone!("open", json!({ "uri": uri }));
        let mut p = uri.split(':').skip(1);
        let (kind, id) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        item(&self.get(&format!("/{kind}s/{id}"))?).ok_or(Error::Missing)
    }
    pub fn songs(&self, of: &Item, next: Option<&str>) -> Res<Paged<Song>> { phone!("songs", json!({ "of": of, "next": next }));
        let id = of.id();
        match of.kind() {
            "album" => {
                let v = self.at(&format!("/albums/{id}/tracks?limit=50"), next)?;
                Ok(Self::paged(&v, |t| song(t).map(|mut t| { t.album = of.title.clone(); t.art = of.art.clone(); t.art_small = of.art_small.clone(); t })))
            }
            "playlist" => Ok(Self::paged(&self.at(&format!("/playlists/{id}/items?limit=50"), next)?, |x| song(if x["item"].is_object() { &x["item"] } else { &x["track"] }))),
            _ => Err(Error::Missing),
        }
    }
    pub fn search(&self, q: &str) -> Res<Vec<Item>> { phone!("search", json!({ "query": q }));
        let v = self.get(&format!("/search?type=track,album,artist,playlist&limit=6&best_match=true&q={}", net::encode(q)))?;
        let mut out: Vec<Item> = v["best_match"]["items"].as_array().into_iter().flatten().filter_map(item).collect();
        // interleave, so every kind is near the front
        for n in 0..6 { for k in ["tracks", "artists", "albums", "playlists"] { if let Some(i) = item(&v[k]["items"][n]) { if !out.iter().any(|o| o.uri == i.uri) { out.push(i); } } } }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_playback() {
        let v = json!({"is_playing": true, "progress_ms": 42000, "shuffle_state": true, "repeat_state": "context", "context": {"uri": "spotify:album:x"},
            "device": {"id": "d", "name": "Kitchen", "type": "Speaker", "is_active": true, "volume_percent": 40, "supports_volume": true},
            "item": {"type": "track", "uri": "spotify:track:1", "name": "Low Sun", "duration_ms": 200000, "artists": [{"name": "Ada Fenn"}, {"name": "Rook"}],
                "album": {"name": "Field Days", "images": [{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "small", "width": 64}]}}});
        let p = playback(&v);
        let t = p.song.unwrap();
        assert_eq!((t.artist.as_str(), t.art.as_str(), t.art_small.as_str()), ("Ada Fenn, Rook", "big", "small"));
        assert_eq!(p.device.unwrap().volume, 40);
    }
    #[test]
    fn missing_fields_are_survivable() {
        assert_eq!(playback(&json!({"item": null})), Playback { repeat: "off".into(), ..Default::default() });
        assert!(item(&json!({"type": "album"})).is_none());
        assert_eq!(picture(&Value::Null, 64), "");
    }
}
