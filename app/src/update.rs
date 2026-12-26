//! Newer versions of this app, by way of the phone.
//!
//! The phone fetches them from this project's releases and hands them over in parts. What may run is not
//! decided here but by `os/rootfs/usr/lib/thingrevived/update`, which is part of the read-only system and
//! checks the signature, and by `start` beside it, which goes back to the built-in app if an update
//! doesn't run.
use crate::{device, link};
use base64::Engine;
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;

const LARGEST: u64 = 64 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Offer { pub version: String, packed: u64, list: String, sig: Vec<u8> }

/// What the row in Settings is about.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Stage { #[default] Idle, Looking, Newest, Ready(Offer), Getting(u64), Done, Failed(String) }

fn numbers(v: &str) -> Option<Vec<u32>> { v.split('.').map(|n| n.parse().ok()).collect() }
pub fn newer(v: &str, than: &str) -> bool { matches!((numbers(v), numbers(than)), (Some(a), Some(b)) if a > b) }

fn offer(list: &str, sig: &str) -> Option<Offer> {
    let of = |k: &str| list.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' '));
    if list.lines().next()? != "thingrevived-app 1" { return None; }
    let (version, packed) = (of("version")?.to_string(), of("packed")?.parse().ok()?);
    numbers(&version)?;
    if packed == 0 || packed > LARGEST { return None; }
    Some(Offer { version, packed, list: list.into(), sig: base64::engine::general_purpose::STANDARD.decode(sig).ok()? })
}

/// Asks the phone for the newest version. None if that is this one.
pub fn look() -> Result<Option<Offer>, String> {
    let l = link::current().ok_or("Open the phone app first")?;
    let m = l.ask("update.look", json!({}), 40).map_err(|e| match e { link::Trouble::Refused { code, .. } if code == "unknown" => "Update the phone app first".to_string(), _ => "Couldn't look. Is the phone online?".to_string() })?;
    let v = &m.head["value"];
    // nothing was released yet
    if v.is_null() { return Ok(None); }
    let o = offer(v["list"].as_str().unwrap_or(""), v["sig"].as_str().unwrap_or("")).ok_or("That version isn't for this Car Thing")?;
    Ok(newer(&o.version, env!("CARGO_PKG_VERSION")).then_some(o))
}

fn state() -> PathBuf { std::env::var_os("THINGREVIVED_STATE").map_or_else(|| "/var/lib/thingrevived".into(), PathBuf::from) }

/// Gets the parts, going on where an earlier try stopped, and has the system check and keep the result.
pub fn get(o: &Offer, progress: impl Fn(u64)) -> Result<(), String> {
    let kept = |e: std::io::Error| format!("Couldn't save it: {e}");
    let dir = state().join("update.new");
    let gz = dir.join("app.gz");
    if std::fs::read_to_string(dir.join("app.txt")).ok().as_deref() != Some(&o.list) { let _ = std::fs::remove_dir_all(&dir); }
    std::fs::create_dir_all(&dir).map_err(kept)?;
    std::fs::write(dir.join("app.txt"), &o.list).map_err(kept)?;
    std::fs::write(dir.join("app.sig"), &o.sig).map_err(kept)?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&gz).map_err(kept)?;
    let mut at = f.metadata().map_err(kept)?.len();
    while at < o.packed {
        progress(at * 100 / o.packed);
        let l = link::current().ok_or("The phone went away. Press to go on.")?;
        // the first one waits for the phone to have all of it
        let m = l.ask("update.part", json!({ "version": o.version, "at": at }), 180).map_err(|_| "It stopped halfway. Press to go on.")?;
        if m.blob.is_empty() || at + m.blob.len() as u64 > o.packed { let _ = std::fs::remove_dir_all(&dir); return Err("It arrived damaged. Press to try again.".into()); }
        f.write_all(&m.blob).map_err(kept)?;
        at += m.blob.len() as u64;
    }
    f.sync_all().map_err(kept)?;
    drop(f);
    match device::helper("update", &["install"]).as_deref() {
        Some("ok") => Ok(()),
        // a system from before there were updates, or a computer
        None => Err("This system can't be updated this way".into()),
        Some(why) => { let _ = std::fs::remove_dir_all(&dir); Err(format!("Not installed: {why}")) }
    }
}

/// Tells `start` that this version runs. Called once it has for a while.
pub fn settled() { if let Some(d) = std::env::var_os("THINGREVIVED_UPDATE") { let _ = std::fs::remove_file(PathBuf::from(d).join("tries")); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("0.3.1", "0.3.0") && newer("0.10.0", "0.9.9") && newer("1.0", "0.9.9"));
        assert!(!newer("0.3.0", "0.3.0") && !newer("0.2.9", "0.3.0") && !newer("x", "0.3.0") && !newer("", "0.3.0"));
    }
    #[test]
    fn offers() {
        let list = "thingrevived-app 1\nversion 0.3.1\nsize 9\nsha256 ab\npacked 5\n";
        let o = offer(list, "AQI=").unwrap();
        assert_eq!((o.version.as_str(), o.packed, o.sig.as_slice()), ("0.3.1", 5, &[1u8, 2][..]));
        assert!(offer(&list.replace("app 1", "app 2"), "AQI=").is_none());
        assert!(offer(&list.replace("packed 5", "packed 99999999999"), "AQI=").is_none());
        assert!(offer(&list.replace("0.3.1", "../x"), "AQI=").is_none());
        assert!(offer(list, "?").is_none());
    }
}
