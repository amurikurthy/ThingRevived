//! The Bluetooth link to the phone app.
//!
//! The Car Thing asks for things by name, such as "library.albums" or "weather", and the phone app gets
//! them itself and sends back the answer. It is not a way onto the internet: the app knows a short list
//! of questions and nothing else. The same list, from the other side, is in `phone/`.
//!
//! What goes over the wire: a message is a length, JSON and then raw bytes (a picture). It is packed if
//! that makes it smaller, then cut into pieces of at most 4 KB, so that a large picture never holds up a
//! small answer. Each piece starts with kind (1), flags (1), length (2) and number (4), high byte first.
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// In the app's list of services too, where the phone looks for it.
pub const UUID: &str = "7d1f7c3a-5e0b-4d57-9a39-6b1d2c0e8f42";
pub const CHANNEL: u16 = 22;
/// Goes up when either side can no longer understand the other.
pub const PROTOCOL: i64 = 1;

const ASK: u8 = 1;
const ANSWER: u8 = 2;
const NEWS: u8 = 3;
const PING: u8 = 4;
const PONG: u8 = 5;
const LAST: u8 = 1;
const PACKED: u8 = 2;
const PIECE: usize = 4096;
const LARGEST: usize = 4 << 20;

#[derive(Debug, Default)]
pub struct Message { pub head: Value, pub blob: Vec<u8> }

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble { Gone, Slow, Refused { code: String, wait: u64, text: String } }
impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Trouble::Gone => f.write_str("the phone app is not connected"), Trouble::Slow => f.write_str("the phone app took too long"), Trouble::Refused { code, text, .. } if text.is_empty() => f.write_str(code), Trouble::Refused { text, .. } => f.write_str(text) }
    }
}

fn pack(m: &Value, blob: &[u8]) -> (Vec<u8>, u8) {
    let head = m.to_string();
    let mut b = Vec::with_capacity(4 + head.len() + blob.len());
    b.extend_from_slice(&(head.len() as u32).to_be_bytes());
    b.extend_from_slice(head.as_bytes());
    b.extend_from_slice(blob);
    // pictures are packed already
    if blob.is_empty() && b.len() > 600 {
        let mut z = GzEncoder::new(Vec::new(), Compression::fast());
        if z.write_all(&b).is_ok() { if let Ok(z) = z.finish() { if z.len() < b.len() { return (z, PACKED); } } }
    }
    (b, 0)
}
fn unpack(b: Vec<u8>, flags: u8) -> Option<Message> {
    let b = if flags & PACKED != 0 { let mut v = Vec::new(); GzDecoder::new(&b[..]).take(LARGEST as u64 * 4).read_to_end(&mut v).ok()?; v } else { b };
    let n = u32::from_be_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let head = serde_json::from_slice(b.get(4..4usize.checked_add(n)?)?).ok()?;
    Some(Message { head, blob: b[4 + n..].to_vec() })
}

type Waiting = HashMap<u32, SyncSender<Message>>;
pub struct Link { out: Mutex<Box<dyn Write + Send>>, waiting: Mutex<Waiting>, next: AtomicU32 }

static NOW: Mutex<Option<Arc<Link>>> = Mutex::new(None);
/// The link, while the phone app is there.
pub fn current() -> Option<Arc<Link>> { NOW.lock().unwrap().clone() }

impl Link {
    fn send(&self, kind: u8, id: u32, m: &Value) -> std::io::Result<()> {
        let (body, flags) = if m.is_null() { (vec![], 0) } else { pack(m, &[]) };
        let mut out = self.out.lock().unwrap();
        let mut rest = &body[..];
        loop {
            let n = rest.len().min(PIECE);
            let last = if n == rest.len() { LAST } else { 0 };
            let mut p = Vec::with_capacity(8 + n);
            p.extend_from_slice(&[kind, flags | last]);
            p.extend_from_slice(&(n as u16).to_be_bytes());
            p.extend_from_slice(&id.to_be_bytes());
            p.extend_from_slice(&rest[..n]);
            out.write_all(&p)?;
            rest = &rest[n..];
            if last != 0 { return out.flush(); }
        }
    }
    /// Waits for the answer, so only for worker threads.
    pub fn ask(&self, what: &str, with: Value, secs: u64) -> Result<Message, Trouble> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = sync_channel(1);
        self.waiting.lock().unwrap().insert(id, tx);
        if self.send(ASK, id, &json!({ "ask": what, "with": with })).is_err() { self.waiting.lock().unwrap().remove(&id); return Err(Trouble::Gone); }
        let r = rx.recv_timeout(Duration::from_secs(secs));
        self.waiting.lock().unwrap().remove(&id);
        let m = r.map_err(|e| match e { std::sync::mpsc::RecvTimeoutError::Timeout => Trouble::Slow, _ => Trouble::Gone })?;
        if let Some(code) = m.head["error"].as_str() { return Err(Trouble::Refused { code: code.into(), wait: m.head["wait"].as_u64().unwrap_or(0), text: m.head["text"].as_str().unwrap_or("").into() }); }
        Ok(m)
    }
    /// Says something that needs no answer.
    pub fn tell(&self, news: Value) { let _ = self.send(NEWS, 0, &news); }
}

/// Runs one connection until it ends. `news` gets what the phone says unasked.
pub fn run(mut from: impl Read, to: impl Write + Send + 'static, hello: Value, news: impl Fn(Message)) -> std::io::Result<()> {
    let link = Arc::new(Link { out: Mutex::new(Box::new(to)), waiting: Default::default(), next: AtomicU32::new(1) });
    link.send(NEWS, 0, &hello)?;
    *NOW.lock().unwrap() = Some(link.clone());
    let r = listen(&mut from, &link, news);
    let mut now = NOW.lock().unwrap();
    // a newer connection may have taken its place
    if now.as_ref().is_some_and(|n| Arc::ptr_eq(n, &link)) { *now = None; }
    link.waiting.lock().unwrap().clear();
    r
}

fn listen(from: &mut impl Read, link: &Link, news: impl Fn(Message)) -> std::io::Result<()> {
    let bad = |t: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, t.to_string());
    let mut parts: HashMap<(u8, u32), Vec<u8>> = HashMap::new();
    loop {
        let mut h = [0u8; 8];
        from.read_exact(&mut h)?;
        let (kind, flags, n, id) = (h[0], h[1], u16::from_be_bytes([h[2], h[3]]) as usize, u32::from_be_bytes([h[4], h[5], h[6], h[7]]));
        if n > PIECE || !(ASK..=PONG).contains(&kind) { return Err(bad("not our protocol")); }
        let mut b = vec![0u8; n];
        from.read_exact(&mut b)?;
        if kind == PING { link.send(PONG, id, &Value::Null)?; continue; }
        let whole = parts.entry((kind, id)).or_default();
        whole.extend_from_slice(&b);
        if whole.len() > LARGEST { return Err(bad("too large")); }
        if flags & LAST == 0 { continue; }
        let whole = parts.remove(&(kind, id)).unwrap_or_default();
        match kind {
            ANSWER => { let w = link.waiting.lock().unwrap().remove(&id); if let (Some(w), Some(m)) = (w, unpack(whole, flags)) { let _ = w.send(m); } }
            NEWS => if let Some(m) = unpack(whole, flags) { news(m); },
            _ => {}
        }
    }
}

/// The same trouble again and again is one line in the log.
pub fn say_once(what: &'static str, why: &impl std::fmt::Display) {
    static LAST: Mutex<Vec<(&str, String)>> = Mutex::new(Vec::new());
    let (why, mut last) = (why.to_string(), LAST.lock().unwrap());
    match last.iter_mut().find(|(w, _)| *w == what) {
        Some((_, l)) if *l == why => return,
        Some((_, l)) => *l = why.clone(),
        None => last.push((what, why.clone())),
    }
    eprintln!("{what}: {why}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    fn piece(kind: u8, flags: u8, id: u32, b: &[u8]) -> Vec<u8> { let mut p = vec![kind, flags]; p.extend((b.len() as u16).to_be_bytes()); p.extend(id.to_be_bytes()); p.extend(b); p }
    #[test]
    fn packs_and_unpacks() {
        for n in [1, 5000] {
            let v = json!({ "x": "ab".repeat(n) });
            let (b, f) = pack(&v, &[]);
            assert_eq!(f & PACKED != 0, n > 1000);
            assert_eq!(unpack(b, f).unwrap().head, v);
        }
        let (b, f) = pack(&json!({}), &[1, 2, 3]);
        assert_eq!(unpack(b, f).unwrap().blob, [1, 2, 3]);
        assert!(unpack(vec![0, 0, 0, 9, 1], 0).is_none());
        assert!(unpack(vec![0xff; 6], 0).is_none());
    }
    #[test]
    fn answers_find_their_question_out_of_order() {
        let (a, mut phone) = UnixStream::pair().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let b = a.try_clone().unwrap();
        std::thread::spawn(move || run(a, b, json!({"news": "hello"}), move |m| tx.send(m.head).unwrap()));
        while current().is_none() { std::thread::sleep(Duration::from_millis(5)); }
        let l = current().unwrap();
        let (l1, l2) = (l.clone(), l.clone());
        let one = std::thread::spawn(move || l1.ask("one", json!({}), 5));
        std::thread::sleep(Duration::from_millis(50));
        let two = std::thread::spawn(move || l2.ask("two", json!({}), 5));
        std::thread::sleep(Duration::from_millis(50));
        let (big, f) = pack(&json!({"v": 1}), &vec![7u8; 9000]);
        phone.write_all(&piece(ANSWER, 0, 1, &big[..4096])).unwrap();
        let (e, _) = pack(&json!({"error": "busy", "wait": 9}), &[]);
        phone.write_all(&piece(ANSWER, LAST, 2, &e)).unwrap();
        assert_eq!(two.join().unwrap().unwrap_err(), Trouble::Refused { code: "busy".into(), wait: 9, text: String::new() });
        phone.write_all(&piece(NEWS, LAST, 0, &pack(&json!({"news": "x"}), &[]).0)).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap()["news"], "x");
        phone.write_all(&piece(ANSWER, 0, 1, &big[4096..8192])).unwrap();
        phone.write_all(&piece(ANSWER, LAST | f, 1, &big[8192..])).unwrap();
        assert_eq!(one.join().unwrap().unwrap().blob.len(), 9000);
        let l3 = l.clone();
        let lost = std::thread::spawn(move || l3.ask("three", json!({}), 5));
        std::thread::sleep(Duration::from_millis(50));
        drop(phone);
        assert_eq!(lost.join().unwrap().unwrap_err(), Trouble::Gone);
    }
}
