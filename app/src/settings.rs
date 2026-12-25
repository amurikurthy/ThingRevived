//! Settings and small caches, written atomically so pulling the plug never corrupts them.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;

pub fn dir() -> PathBuf {
    std::env::var_os("THINGREVIVED_STATE").map(PathBuf::from).unwrap_or_else(|| "/var/lib/thingrevived".into())
}

/// Writing waits for the storage, so it has a thread of its own and the drawing thread never waits.
pub fn save<T: Serialize>(name: &str, v: &T) {
    static TO: OnceLock<Sender<(String, Vec<u8>)>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (tx, rx) = channel::<(String, Vec<u8>)>();
        std::thread::Builder::new().name("save".into()).spawn(move || for (n, b) in rx { write(&n, &b); }).unwrap();
        tx
    });
    if let Ok(b) = serde_json::to_vec(v) { let _ = to.send((name.into(), b)); }
}
fn write(name: &str, b: &[u8]) {
    let go = || -> std::io::Result<()> {
        let d = dir();
        std::fs::create_dir_all(&d)?;
        let tmp = d.join(format!("{name}.tmp"));
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(b)?;
        f.sync_data()?;
        std::fs::rename(tmp, d.join(name))
    };
    if let Err(e) = go() { eprintln!("save {name}: {e}"); }
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// added to every song: positive shows lyrics earlier
    pub lyrics_ms: i32,
    /// extra adjustment per song, newest last, at most 400
    pub song_ms: Vec<(String, i32)>,
    pub auto_brightness: bool,
    pub brightness: i32,
    pub fahrenheit: bool,
    pub clock_24h: bool,
    pub place: Option<Place>,
    pub timezone: String,
    pub saver_minutes: i32,
    pub knob_reversed: bool,
    pub volume_step: i32,
    pub presets: BTreeMap<u8, Preset>,
    pub show_perf: bool,
    /// draw twice for each refresh of the panel
    pub fps_120: bool,
    /// SSH is off again after every restart
    #[serde(skip)]
    pub ssh: bool,
    pub last_device: String,
    pub setup_done: bool,
    /// Spotify is linked in the phone app, as far as it last said
    pub phone_linked: bool,
    pub tether: bool,
    /// what a preset button does when it does not play something kept on it
    pub buttons: BTreeMap<u8, String>,
    pub accent: usize,
    pub pop_ups: bool,
    /// shown on screen while SSH is on, never written to disk
    #[serde(skip)]
    pub ssh_password: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Place { pub name: String, pub lat: f64, pub lon: f64 }
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Preset { pub uri: String, pub name: String }

impl Default for Settings {
    fn default() -> Self {
        Self {
            lyrics_ms: 0, song_ms: vec![], auto_brightness: true, brightness: 70, fahrenheit: true, clock_24h: false, place: None,
            timezone: String::new(), saver_minutes: 5, knob_reversed: false, volume_step: 4, presets: BTreeMap::new(), show_perf: false, fps_120: true, ssh: false, last_device: String::new(), setup_done: false, phone_linked: false, tether: false, buttons: BTreeMap::new(), accent: 0, pop_ups: true, ssh_password: String::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self { load("settings.json") }
    pub fn save(&self) { save("settings.json", self) }
    pub fn ssh_note(&self) -> &str { if !self.ssh { "Off until you turn it on, and again after a restart" } else if self.ssh_password.is_empty() { "Starting" } else { &self.ssh_password } }
    pub fn song_offset(&self, key: &str) -> i32 { self.song_ms.iter().find(|s| s.0 == key).map_or(0, |s| s.1) }
    pub fn set_song_offset(&mut self, key: &str, ms: i32) {
        self.song_ms.retain(|s| s.0 != key);
        if ms != 0 { self.song_ms.push((key.into(), ms)); }
        if self.song_ms.len() > 400 { self.song_ms.remove(0); }
    }
}

/// "0.4 s earlier"
pub fn offset_label(ms: i32) -> String {
    match ms { 0 => "In sync".into(), m => format!("{}.{} s {}", m.abs() / 1000, (m.abs() % 1000) / 100, if m > 0 { "earlier" } else { "later" }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offsets() {
        let mut s = Settings::default();
        s.set_song_offset("a", 300);
        s.set_song_offset("a", -200);
        assert_eq!(s.song_offset("a"), -200);
        s.set_song_offset("a", 0);
        assert!(s.song_ms.is_empty());
        for i in 0..450 { s.set_song_offset(&i.to_string(), 100); }
        assert_eq!(s.song_ms.len(), 400);
        assert_eq!(offset_label(400), "0.4 s earlier");
        assert_eq!(offset_label(-1200), "1.2 s later");
    }
}
