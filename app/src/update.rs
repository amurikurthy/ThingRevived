//! Updates that come from the phone app.
//!
//! An update names every file of the finished system with its checksum, and brings the ones that differ from
//! the versions before it. The list is signed, so nothing but an update made with the project's own key gets
//! in. It goes to the half of the storage that is not in use: the running system stays as it is, and the
//! boot loader returns to it if the new one does not get its first picture up.
//!
//!     "TRUPDATE1\n"  length of the list (4 bytes)  signature (64)  the list, gzip  the files, each gzip
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{lchown, symlink, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const MAGIC: &[u8; 10] = b"TRUPDATE1\n";
/// The matching secret key signs updates and is kept out of the repository.
const KEY: &str = include_str!("../../os/update-key.pub");
/// How the storage is divided. An update for another division has to be flashed.
pub const LAYOUT: u32 = 3;
const PIECE: u64 = 256 << 10;
pub const RUNNING: &str = env!("CARGO_PKG_VERSION");

fn bad(m: impl Into<String>) -> io::Error { io::Error::other(m.into()) }

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Entry {
    /// from the top of the system, or of the boot files
    p: String,
    /// "f", "l" or "d"
    t: String,
    m: u32,
    o: (u32, u32),
    s: u64,
    h: String,
    /// where a link leads
    to: String,
    /// what a program may do without being root, as the file system keeps it
    c: String,
    /// where the file is among the files, if the update brings it, and its size there
    at: Option<u64>,
    z: u64,
}
#[derive(Deserialize, Debug, Clone)]
pub struct List { pub version: String, pub layout: u32, pub size: u64, root: Vec<Entry>, boot: Vec<Entry> }

pub struct Package { file: File, files_at: u64, pub list: List }
impl Package {
    pub fn open(p: &Path) -> io::Result<Self> { Self::open_with(p, KEY.trim()) }
    fn open_with(p: &Path, key: &str) -> io::Result<Self> {
        let mut file = File::open(p)?;
        let mut head = [0u8; 78];
        file.read_exact(&mut head)?;
        if &head[..10] != MAGIC { return Err(bad("this is not an update")); }
        let n = u32::from_le_bytes(head[10..14].try_into().unwrap()) as usize;
        if n > 16 << 20 { return Err(bad("this is not an update")); }
        let mut list = vec![0; n];
        file.read_exact(&mut list)?;
        let ok = || -> Option<()> {
            let k = ed25519_compact::PublicKey::from_slice(&unhex(key)?).ok()?;
            k.verify(&list, &ed25519_compact::Signature::from_slice(&head[14..78]).ok()?).ok()
        };
        ok().ok_or_else(|| bad("the update is not signed by ThingRevived"))?;
        let list: List = serde_json::from_reader(GzDecoder::new(&list[..]))?;
        if file.metadata()?.len() != list.size + 78 + n as u64 { return Err(bad("the update is not complete")); }
        Ok(Self { file, files_at: 78 + n as u64, list })
    }
    fn unpack(&mut self, e: &Entry, to: &Path, mode: u32) -> io::Result<()> {
        let at = e.at.ok_or_else(|| bad(format!("{} differs from what the update expects. This version has to be flashed", e.p)))?;
        self.file.seek(SeekFrom::Start(self.files_at + at))?;
        let mut from = GzDecoder::new((&self.file).take(e.z));
        let mut out = fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(to)?;
        let mut h = Sha256::new();
        let mut b = vec![0; 128 << 10];
        loop { let n = from.read(&mut b)?; if n == 0 { break; } h.update(&b[..n]); out.write_all(&b[..n])?; }
        if hex(&h.finalize()) != e.h { return Err(bad(format!("{} is damaged in the update", e.p))); }
        Ok(())
    }
    /// Makes a folder match a list: what is not on it goes, and what differs comes from the update.
    /// `plain` is for the boot files, whose file system knows no owners or modes.
    fn apply(&mut self, boot: bool, top: &Path, plain: bool, step: &mut dyn FnMut(f32)) -> io::Result<()> {
        let list = if boot { self.list.boot.clone() } else { self.list.root.clone() };
        if list.is_empty() { return Err(bad("the update is empty")); }
        for e in &list { if e.p.is_empty() || e.p.starts_with('/') || e.p.split('/').any(|x| x == ".." || x == "." || x.is_empty()) { return Err(bad("the update names a place outside the system")); } }
        let known: HashSet<&str> = list.iter().map(|e| e.p.as_str()).collect();
        clear(top, top, &known)?;
        let own = !plain && unsafe { libc::geteuid() } == 0;
        for (i, e) in list.iter().enumerate() {
            if i % 64 == 0 { step(i as f32 / list.len() as f32); }
            let p = top.join(&e.p);
            let now = fs::symlink_metadata(&p).ok();
            let kind = now.as_ref().map(|m| if m.is_dir() { "d" } else if m.is_symlink() { "l" } else if m.is_file() { "f" } else { "?" });
            if kind.is_some_and(|k| k != e.t) { remove(&p)?; }
            let same = kind == Some(e.t.as_str());
            match e.t.as_str() {
                "d" => { if !same { fs::create_dir(&p)?; } }
                "l" => if !same || fs::read_link(&p)?.as_os_str() != e.to.as_str() { if same { fs::remove_file(&p)?; } symlink(&e.to, &p)?; },
                "f" => if !same || now.as_ref().unwrap().len() != e.s || sum(&p)? != e.h {
                    if same { fs::remove_file(&p)?; }
                    self.unpack(e, &p, 0o600)?;
                    if !e.c.is_empty() && own { set_caps(&p, &unhex(&e.c).ok_or_else(|| bad("bad list"))?)?; }
                },
                _ => return Err(bad("the update holds something unknown")),
            }
            if plain { continue; }
            let now = fs::symlink_metadata(&p)?;
            if own && (now.uid(), now.gid()) != e.o { lchown(&p, Some(e.o.0), Some(e.o.1))?; }
            if e.t != "l" && now.permissions().mode() & 0o7777 != e.m { fs::set_permissions(&p, fs::Permissions::from_mode(e.m))?; }
        }
        Ok(())
    }
    fn check(&self, boot: bool, top: &Path, step: &mut dyn FnMut(f32)) -> io::Result<()> {
        let list = if boot { &self.list.boot } else { &self.list.root };
        for (i, e) in list.iter().enumerate() {
            if i % 64 == 0 { step(i as f32 / list.len() as f32); }
            let p = top.join(&e.p);
            let ok = match e.t.as_str() { "d" => p.is_dir(), "l" => fs::read_link(&p)?.as_os_str() == e.to.as_str(), _ => sum(&p)? == e.h };
            if !ok { return Err(bad(format!("{} was not written properly", e.p))); }
        }
        Ok(())
    }
}
/// Removes what the list does not name.
fn clear(top: &Path, at: &Path, known: &HashSet<&str>) -> io::Result<()> {
    for f in fs::read_dir(at)? {
        let f = f?;
        let p = f.path();
        let name = p.strip_prefix(top).unwrap().to_string_lossy().into_owned();
        if name == "lost+found" { continue; }
        if !known.contains(name.as_str()) { remove(&p)?; } else if f.file_type()?.is_dir() { clear(top, &p, known)?; }
    }
    Ok(())
}
fn remove(p: &Path) -> io::Result<()> { if fs::symlink_metadata(p)?.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) } }
fn sum(p: &Path) -> io::Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut b = vec![0; 128 << 10];
    loop { let n = f.read(&mut b)?; if n == 0 { return Ok(hex(&h.finalize())); } h.update(&b[..n]); }
}
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> { if s.len() % 2 != 0 || !s.is_ascii() { return None; } (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect() }
fn set_caps(p: &Path, v: &[u8]) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let p = std::ffi::CString::new(p.as_os_str().as_bytes())?;
    if unsafe { libc::setxattr(p.as_ptr(), c"security.capability".as_ptr(), v.as_ptr().cast(), v.len(), 0) } != 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}
/// Whether `a` is a later version than `b`.
pub fn newer(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Vec<u32> { s.split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    n(a) > n(b)
}

// ---- installing, as a program of its own ------------------------------------------------------------------

/// The app draws from this while the other program works.
const PROGRESS: &str = "/run/thingrevived/update";
pub fn folder() -> PathBuf { crate::settings::dir().join("update") }
fn package() -> PathBuf { folder().join("car.update") }
fn wanted() -> PathBuf { folder().join("wanted") }

fn run(p: &str, a: &[&str]) -> io::Result<()> {
    let s = Command::new(p).args(a).status()?;
    if s.success() { Ok(()) } else { Err(bad(format!("{p} {}: {s}", a.join(" ")))) }
}
fn say(part: f32, what: &str) { let _ = fs::write(format!("{PROGRESS}.new"), format!("{part:.3} {what}")).and_then(|_| fs::rename(format!("{PROGRESS}.new"), PROGRESS)); }
/// "a" or "b", from what the boot loader told the kernel.
fn slot() -> io::Result<(&'static str, &'static str)> {
    let c = fs::read_to_string("/proc/cmdline")?;
    if c.contains("PARTLABEL=root_b") { Ok(("b", "a")) } else if c.contains("PARTLABEL=root_a") { Ok(("a", "b")) } else { Err(bad("can't tell which half of the storage is in use")) }
}
fn copy(from: &str, to: &str, step: &mut dyn FnMut(f32)) -> io::Result<()> {
    let mut f = File::open(from)?;
    let mut t = fs::OpenOptions::new().write(true).open(to)?;
    let (all, room) = (f.seek(SeekFrom::End(0))?, t.seek(SeekFrom::End(0))?);
    if room < all { return Err(bad(format!("{to} is too small"))); }
    f.rewind()?; t.rewind()?;
    let mut b = vec![0; 4 << 20];
    let mut done = 0;
    loop { let n = f.read(&mut b)?; if n == 0 { break; } t.write_all(&b[..n])?; done += n as u64; step(done as f32 / all as f32); }
    t.sync_all()
}

/// `thingrevived --install-update`, run by a service of its own.
pub fn install() -> i32 {
    match try_install() {
        Ok(v) => { say(1.0, "Restarting"); eprintln!("update: {v} is in place, restarting"); let _ = run("systemctl", &["reboot"]); 0 }
        Err(e) => { eprintln!("update: {e}"); let _ = fs::remove_file(package()); say(-1.0, &e.to_string()); 1 }
    }
}
fn try_install() -> io::Result<String> {
    say(0.0, "Checking the update");
    let mut p = Package::open(&package())?;
    if p.list.layout != LAYOUT { return Err(bad("this version has to be flashed")); }
    if !newer(&p.list.version, RUNNING) { return Err(bad(format!("version {} is not newer than this one", p.list.version))); }
    let (here, there) = slot()?;
    let part = |what: &str, s: &str| format!("/dev/disk/by-partlabel/{what}_{s}");
    let at = Path::new("/run/thingrevived/new");
    let mount = at.to_string_lossy().into_owned();
    fs::create_dir_all(at)?;
    let _ = Command::new("umount").arg("-q").arg(at).status();
    // until the new half is whole, the boot loader must not think of it
    run("fw_setenv", &[&format!("slot_{there}_tries"), "0"])?;
    for (boot, what, kind, from, to) in [(false, "root", "ext4", 0.02, 0.85), (true, "boot", "vfat", 0.85, 0.99)] {
        let (old, new) = (part(what, here), part(what, there));
        let span = to - from;
        copy(&old, &new, &mut |x| say(from + span * 0.4 * x, "Copying the system"))?;
        // 1 means that it put something right, such as a count left over from the copy being in use
        if !boot && Command::new("e2fsck").args(["-fy", &new]).status()?.code().is_none_or(|c| c > 1) { return Err(bad("the copy of the system is damaged")); }
        run("mount", &["-t", kind, "-o", "noatime", &new, &mount])?;
        let done = p.apply(boot, at, boot, &mut |x| say(from + span * (0.4 + 0.3 * x), "Putting the new version in place"));
        run("umount", &[&mount])?;
        done?;
        // read back from the storage, not from memory
        run("blockdev", &["--flushbufs", &new])?;
        run("mount", &["-t", kind, "-o", "ro", &new, &mount])?;
        let ok = p.check(boot, at, &mut |x| say(from + span * (0.7 + 0.3 * x), "Checking every file"));
        run("umount", &[&mount])?;
        ok?;
    }
    fs::write(wanted(), &p.list.version)?;
    let _ = fs::remove_file(package());
    unsafe { libc::sync() };
    run("fw_setenv", &[&format!("slot_{there}_tries"), "2"])?;
    run("fw_setenv", &["update_trial", "1"])?;
    run("fw_setenv", &["slot_active", there])?;
    unsafe { libc::sync() };
    Ok(p.list.version)
}

// ---- in the app -----------------------------------------------------------------------------------------

#[derive(Default)]
pub struct State {
    /// what the phone has for us
    pub offer: Option<(String, u64)>,
    pub running: bool,
    /// from here on it can't be stopped
    pub installing: bool,
}
impl State { pub fn busy(&self) -> bool { self.installing } }

/// What came of the last update: the version it was for, and whether this is it.
pub fn outcome() -> Option<(String, bool)> {
    let v = fs::read_to_string(wanted()).ok()?;
    let _ = fs::remove_file(wanted());
    let ok = v == RUNNING;
    Some((v, ok))
}
/// Brings the update over from the phone, going on where it stopped before.
pub fn fetch(version: &str, size: u64, stop: &dyn Fn() -> bool, step: &dyn Fn(f32)) -> io::Result<()> {
    let dir = folder();
    fs::create_dir_all(&dir)?;
    let part = dir.join(format!("{version}-{size}.part"));
    // what is left of any other version goes
    for f in fs::read_dir(&dir)?.flatten() { if f.path() != part { let _ = fs::remove_file(f.path()); } }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&part)?;
    let mut at = f.metadata()?.len();
    let mut since = std::time::Instant::now();
    while at < size {
        if stop() { return Err(io::ErrorKind::Interrupted.into()); }
        step(at as f32 / size as f32);
        let r = crate::link::current().ok_or("the phone app is not connected".to_string())
            .and_then(|l| l.ask("update.part", serde_json::json!({ "version": version, "at": at, "size": PIECE.min(size - at) }), 30).map_err(|e| e.to_string()));
        match r {
            Ok(b) if !b.blob.is_empty() && b.blob.len() as u64 <= size - at => { f.write_all(&b.blob)?; at += b.blob.len() as u64; since = std::time::Instant::now(); }
            Ok(_) => return Err(bad("the phone sent something else")),
            Err(e) if since.elapsed().as_secs() > 180 => return Err(bad(e)),
            Err(_) => std::thread::sleep(std::time::Duration::from_secs(2)),
        }
    }
    f.sync_all()?;
    drop(f);
    if let Err(e) = Package::open(&part) { let _ = fs::remove_file(&part); return Err(e); }
    fs::rename(&part, package())
}
/// How far the other program is: a part of the whole, or below nothing if it failed, and words for it.
pub fn progress() -> Option<(f32, String)> { let s = fs::read_to_string(PROGRESS).ok()?; let (n, w) = s.split_once(' ')?; Some((n.parse().ok()?, w.to_string())) }
pub fn begin() { let _ = fs::remove_file(PROGRESS); crate::device::helper("update", &[]); }

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    fn keys(n: u8) -> ed25519_compact::KeyPair { ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([n; 32])) }
    fn gz(b: &[u8]) -> Vec<u8> { let mut e = GzEncoder::new(vec![], Compression::fast()); e.write_all(b).unwrap(); e.finish().unwrap() }
    fn made(dir: &Path, files: &[(&str, &str, bool)], pair: &ed25519_compact::KeyPair) -> PathBuf {
        let (mut body, mut root) = (vec![], vec![serde_json::json!({ "p": "etc", "t": "d", "m": 0o755 }), serde_json::json!({ "p": "link", "t": "l", "to": "etc/a" })]);
        for (p, text, brought) in files {
            let z = gz(text.as_bytes());
            let mut e = serde_json::json!({ "p": p, "t": "f", "m": 0o640, "s": text.len(), "h": hex(&Sha256::digest(text.as_bytes())) });
            if *brought { e["at"] = body.len().into(); e["z"] = z.len().into(); body.extend(z); }
            root.push(e);
        }
        let list = gz(serde_json::json!({ "version": "9.0.0", "layout": LAYOUT, "size": body.len(), "root": root, "boot": [] }).to_string().as_bytes());
        let mut all = MAGIC.to_vec();
        all.extend((list.len() as u32).to_le_bytes());
        all.extend(pair.sk.sign(&list, None).as_ref());
        all.extend(list); all.extend(body);
        let p = dir.join("u");
        fs::write(&p, all).unwrap();
        p
    }
    fn folder(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("tr-update-{n}-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(d.join("top/etc/old")).unwrap(); d }
    #[test]
    fn a_folder_becomes_the_new_version() {
        let (d, pair) = (folder("ok"), keys(1));
        let key = hex(pair.pk.as_ref());
        let top = d.join("top");
        for (p, t) in [("etc/a", "one"), ("etc/b", "same"), ("etc/old/c", "gone"), ("gone", "x")] { fs::write(top.join(p), t).unwrap(); }
        let f = made(&d, &[("etc/a", "two", true), ("etc/b", "same", false), ("new", "three", true)], &pair);
        let mut p = Package::open_with(&f, &key).unwrap();
        p.list.root.iter_mut().for_each(|e| e.o = unsafe { (libc::geteuid(), libc::getegid()) });
        assert!(p.check(false, &top, &mut |_| ()).is_err());
        p.apply(false, &top, false, &mut |_| ()).unwrap();
        p.check(false, &top, &mut |_| ()).unwrap();
        assert_eq!(fs::read_to_string(top.join("link")).unwrap(), "two");
        assert!(!top.join("gone").exists() && !top.join("etc/old").exists());
        assert_eq!(fs::metadata(top.join("new")).unwrap().permissions().mode() & 0o7777, 0o640);
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_whole_signed_updates_get_in() {
        let (d, pair) = (folder("bad"), keys(1));
        let key = hex(pair.pk.as_ref());
        let f = made(&d, &[("etc/a", "two", true)], &pair);
        assert!(Package::open_with(&f, &hex(keys(2).pk.as_ref())).is_err());
        assert!(Package::open(&f).is_err());
        let mut b = fs::read(&f).unwrap();
        // a changed list, a missing end, and a damaged file
        b[90] ^= 1; fs::write(&f, &b).unwrap(); assert!(Package::open_with(&f, &key).is_err());
        b[90] ^= 1; fs::write(&f, &b[..b.len() - 1]).unwrap(); assert!(Package::open_with(&f, &key).is_err());
        let n = b.len(); b[n - 12] ^= 1; fs::write(&f, &b).unwrap();
        assert!(Package::open_with(&f, &key).unwrap().apply(false, &d.join("top"), false, &mut |_| ()).is_err());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn files_that_differ_need_flashing() {
        let (d, pair) = (folder("base"), keys(1));
        let f = made(&d, &[("etc/b", "same", false)], &pair);
        fs::write(d.join("top/etc/b"), "changed").unwrap();
        let e = Package::open_with(&f, &hex(pair.pk.as_ref())).unwrap().apply(false, &d.join("top"), false, &mut |_| ()).unwrap_err();
        assert!(e.to_string().contains("flashed"), "{e}");
        fs::remove_dir_all(d).unwrap();
    }
    /// For tests/update.sh: a real update onto a real system. It has to become what the update was made from.
    #[test]
    #[ignore]
    fn a_real_one() {
        let at = |n: &str| PathBuf::from(std::env::var(n).unwrap_or_else(|_| panic!("{n} is not set")));
        let mut p = Package::open_with(&at("UPDATE"), &std::env::var("KEY").unwrap()).unwrap();
        for (boot, top) in [(true, at("BOOT")), (false, at("SYSTEM"))] {
            assert!(p.check(boot, &top, &mut |_| ()).is_err(), "it was the new version already");
            p.apply(boot, &top, boot, &mut |_| ()).unwrap();
            p.check(boot, &top, &mut |_| ()).unwrap();
        }
    }
    #[test]
    fn versions() { assert!(newer("0.10.0", "0.9.9") && newer("1.0", "0.3.0") && !newer("0.3.0", "0.3.0") && !newer("0.2.9", "0.3.0")); }
}
