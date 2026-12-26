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
    /// the same for every song: positive shows lyrics earlier
    pub lyrics_ms: i32,
    /// how large everything is, in models::SCALES
    pub size: usize,
    /// chosen in Settings, and not just what it started with
    pub size_picked: bool,
    pub auto_brightness: bool,
    pub brightness: i32,
    pub fahrenheit: bool,
    pub clock_24h: bool,
    pub place: Option<Place>,
    pub timezone: String,
    pub saver_minutes: i32,
    pub presets: BTreeMap<u8, Preset>,
    /// SSH is off again after every restart
    #[serde(skip)]
    pub ssh: bool,
    pub last_device: String,
    pub setup_done: bool,
    /// Spotify is linked in the phone app, as far as it last said
    pub phone_linked: bool,
    /// what a preset button does when it does not play something kept on it
    pub buttons: BTreeMap<u8, String>,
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
            lyrics_ms: 0, size: 3, size_picked: false, auto_brightness: true, brightness: 70, fahrenheit: true, clock_24h: false, place: None,
            timezone: String::new(), saver_minutes: 5, presets: BTreeMap::new(), ssh: false, last_device: String::new(), setup_done: false, phone_linked: false, buttons: BTreeMap::new(), pop_ups: true, ssh_password: String::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self { let mut s: Self = load("settings.json"); s.grow(); s }
    /// Up to 0.3.1 everything started out as Large. Whoever never chose a size gets the one it starts with now.
    fn grow(&mut self) { if !self.size_picked && self.size == 2 { self.size = 3; } }
    pub fn save(&self) { save("settings.json", self) }
    pub fn ssh_note(&self) -> &str { if !self.ssh { "Off until you turn it on, and again after a restart" } else if self.ssh_password.is_empty() { "Starting" } else { &self.ssh_password } }
}

/// "0.4 s earlier"
pub fn offset_label(ms: i32) -> String {
    match ms { 0 => "In sync".into(), m => format!("{}.{} s {}", m.abs() / 1000, (m.abs() % 1000) / 100, if m > 0 { "earlier" } else { "later" }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_never_chose_a_size_gets_the_new_one() {
        let of = |j: &str| { let mut s: Settings = serde_json::from_str(j).unwrap(); s.grow(); s.size };
        assert_eq!((of("{}"), of(r#"{"size":2}"#), of(r#"{"size":1}"#), of(r#"{"size":2,"size_picked":true}"#)), (3, 3, 1, 2));
    }
    #[test]
    fn offsets() {
        assert_eq!(offset_label(400), "0.4 s earlier");
        assert_eq!(offset_label(-1200), "1.2 s later");
    }
}
