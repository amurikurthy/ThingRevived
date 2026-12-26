//! AVRCP controller: reads what the phone is playing, the way a car stereo does.
//!
//! We speak the protocol ourselves instead of using BlueZ's player object, because Android tells
//! every device that is not the active speaker that playback is PAUSED and ignores its transport
//! keys (`Device::PlaybackStatusNotificationResponse` and the pass-through handler in Android's
//! `system/profile/avrcp/device.cc`). Song details and position are still sent. So we poll the
//! position, call it playing while the position moves, and send keys over HID instead (`hid.rs`).
use super::l2cap::Channel;
use std::io;
use std::time::{Duration, Instant};

pub const PSM_AVCTP: u16 = 0x17;
const PID_AVRCP: u16 = 0x110E;
const COMPANY_BT_SIG: [u8; 3] = [0x00, 0x19, 0x58];

// AV/C ctypes
const STATUS: u8 = 0x1;
const CONTROL: u8 = 0x0;
const NOTIFY: u8 = 0x3;
const RSP_NOT_IMPLEMENTED: u8 = 0x8;
const RSP_ACCEPTED: u8 = 0x9;
const RSP_STABLE: u8 = 0xC;
const RSP_CHANGED: u8 = 0xD;
const RSP_INTERIM: u8 = 0xF;

// PDUs
const GET_CAPABILITIES: u8 = 0x10;
const LIST_SETTINGS: u8 = 0x11;
const GET_SETTING: u8 = 0x13;
const SET_SETTING: u8 = 0x14;
const GET_ATTRIBUTES: u8 = 0x20;
const GET_PLAY_STATUS: u8 = 0x30;
const REGISTER_NOTIFICATION: u8 = 0x31;
const REQUEST_CONTINUING: u8 = 0x40;

const EV_STATUS: u8 = 0x01;
const EV_TRACK: u8 = 0x02;
const EV_SETTINGS: u8 = 0x08;

pub const SETTING_REPEAT: u8 = 2;
pub const SETTING_SHUFFLE: u8 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u32,
    pub art_handle: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Song(Song),
    /// position, duration, playing
    Position(u32, u32, bool),
    Settings { shuffle: Option<bool>, repeat: Option<u8> },
}

/// Decides "playing" from the position alone. See the module note.
#[derive(Default)]
pub struct Motion { last: Option<(u32, Instant)>, playing: bool, still: u8 }
impl Motion {
    pub fn feed(&mut self, pos: u32, claimed_playing: bool, now: Instant) -> bool {
        if claimed_playing { self.playing = true; self.still = 0; self.last = Some((pos, now)); return true; }
        if let Some((p, t)) = self.last {
            let moved = pos.wrapping_sub(p) as i32;
            let wall = now.duration_since(t).as_millis() as i32;
            if wall < 150 { return self.playing; }
            // a seek jumps by more than the clock; normal play tracks it closely
            if moved > wall / 3 && moved < wall * 3 + 1500 { self.playing = true; self.still = 0; }
            else if moved == 0 {
                // some players publish position in coarse steps: need two still polls
                self.still += 1;
                if self.still >= 2 { self.playing = false; }
            }
        }
        self.last = Some((pos, now));
        self.playing
    }
    pub fn assume(&mut self, playing: bool) { self.playing = playing; self.still = 0; self.last = None; }
}

/// One frame of the AVCTP control channel.
fn avctp(label: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![label << 4, (PID_AVRCP >> 8) as u8, PID_AVRCP as u8];
    v.extend_from_slice(body);
    v
}

fn vendor(ctype: u8, pdu: u8, params: &[u8]) -> Vec<u8> {
    let mut v = vec![ctype, 0x48, 0x00]; // panel subunit, vendor dependent
    v.extend_from_slice(&COMPANY_BT_SIG);
    v.extend_from_slice(&[pdu, 0, (params.len() >> 8) as u8, params.len() as u8]);
    v.extend_from_slice(params);
    v
}

pub struct Response { ctype: u8, pdu: u8, packet: u8, params: Vec<u8> }

fn parse_vendor(body: &[u8]) -> Option<Response> {
    if body.len() < 10 || body[2] != 0x00 || body[3..6] != COMPANY_BT_SIG { return None; }
    let len = u16::from_be_bytes([body[8], body[9]]) as usize;
    let end = (10 + len).min(body.len());
    Some(Response { ctype: body[0] & 0xF, pdu: body[6], packet: body[7] & 3, params: body[10..end].to_vec() })
}

pub fn parse_attributes(p: &[u8]) -> Song {
    let mut s = Song::default();
    let Some(&n) = p.first() else { return s };
    let mut i = 1;
    for _ in 0..n {
        if i + 8 > p.len() { break; }
        let id = u32::from_be_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
        let len = u16::from_be_bytes([p[i + 6], p[i + 7]]) as usize;
        let end = (i + 8 + len).min(p.len());
        let v = String::from_utf8_lossy(&p[i + 8..end]).trim().to_string();
        match id {
            1 => s.title = v,
            2 => s.artist = v,
            3 => s.album = v,
            7 => s.duration_ms = v.parse().unwrap_or(0),
            8 => s.art_handle = v,
            _ => {}
        }
        i = end;
    }
    s
}

pub struct Client {
    ch: Channel,
    label: u8,
    /// AVCTP reassembly for replies split over several L2CAP packets
    partial: Option<(u8, Vec<u8>)>,
    events: Vec<u8>,
    settings: Vec<u8>,
    song: Song,
    motion: Motion,
    notify_labels: Vec<(u8, u8)>,
    refresh_song: bool,
    refresh_settings: bool,
    /// Questions in a row that the phone left unanswered.
    silent: u8,
}

/// Commands from the player to this link.
pub enum Command { Set { attr: u8, value: u8 }, Expect { playing: bool }, Stop }

impl Client {
    pub fn new(ch: Channel) -> io::Result<Self> {
        ch.set_timeout(Duration::from_millis(1500))?;
        Ok(Self { ch, label: 0, partial: None, events: vec![], settings: vec![], song: Song::default(), motion: Motion::default(), notify_labels: vec![], refresh_song: true, refresh_settings: true, silent: 0 })
    }

    fn next_label(&mut self) -> u8 {
        // keep clear of labels held by outstanding notifications
        for _ in 0..16 {
            self.label = (self.label + 1) & 0xF;
            if !self.notify_labels.iter().any(|(l, _)| *l == self.label) { break; }
        }
        self.label
    }

    /// Returns (label, is_response, AV/C body) once a whole message has arrived.
    fn read_message(&mut self) -> io::Result<Option<(u8, bool, Vec<u8>)>> {
        let mut buf = [0u8; 2048];
        let n = self.ch.recv(&mut buf)?;
        let b = &buf[..n];
        let (label, kind, cr) = (b[0] >> 4, (b[0] >> 2) & 3, b[0] & 2 != 0);
        Ok(match kind {
            0 if n >= 3 => Some((label, cr, b[3..].to_vec())),
            1 if n >= 4 => { self.partial = Some((label, b[4..].to_vec())); None }
            2 | 3 => {
                match self.partial.as_mut() {
                    Some((l, acc)) if *l == label => acc.extend_from_slice(&b[1..]),
                    _ => return Ok(None),
                }
                if kind == 3 { self.partial.take().map(|(l, acc)| (l, cr, acc)) } else { None }
            }
            _ => None,
        })
    }

    /// Everything that is not the reply being waited for: notifications, and commands from the phone.
    fn handle_other(&mut self, label: u8, is_rsp: bool, body: &[u8]) -> io::Result<()> {
        if !is_rsp {
            // The phone may ask us things too. We are only a controller: say so, politely.
            let mut r = body.to_vec();
            if let Some(b) = r.first_mut() { *b = RSP_NOT_IMPLEMENTED; }
            let mut f = avctp(label, &r);
            f[0] |= 2;
            return self.ch.send(&f);
        }
        let Some(r) = parse_vendor(body) else { return Ok(()) };
        if r.pdu != REGISTER_NOTIFICATION { return Ok(()); }
        match r.ctype {
            RSP_CHANGED => {
                self.notify_labels.retain(|(l, _)| *l != label);
                match r.params.first() {
                    Some(&EV_TRACK) => self.refresh_song = true,
                    Some(&EV_SETTINGS) => self.refresh_settings = true,
                    _ => {}
                }
            }
            RSP_INTERIM => {}
            _ => {
                // refused: do not ask for this event again
                if let Some(i) = self.notify_labels.iter().position(|(l, _)| *l == label) {
                    let ev = self.notify_labels.remove(i).1;
                    self.events.retain(|e| *e != ev);
                }
            }
        }
        Ok(())
    }

    fn request(&mut self, ctype: u8, pdu: u8, params: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let label = self.next_label();
        self.ch.send(&avctp(label, &vendor(ctype, pdu, params)))?;
        let mut whole = Vec::new();
        let mut want = label;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let got = match self.read_message() {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => None,
                other => Some(other?),
            };
            // A phone that wakes up, or is busy with the radio, skips an answer now and then. Only one that
            // says nothing at all any more is given up.
            if got.is_none() || Instant::now() > deadline {
                self.silent += 1;
                if self.silent > 6 { return Err(io::Error::new(io::ErrorKind::TimedOut, "the phone stopped answering")); }
                return Ok(None);
            }
            self.silent = 0;
            let Some((l, is_rsp, body)) = got.flatten() else { continue };
            if !is_rsp || l != want { self.handle_other(l, is_rsp, &body)?; continue; }
            let Some(r) = parse_vendor(&body) else {
                // e.g. a bare NOT IMPLEMENTED without the vendor header
                return Ok(None);
            };
            if r.ctype != RSP_STABLE && r.ctype != RSP_ACCEPTED { return Ok(None); }
            whole.extend_from_slice(&r.params);
            // AVRCP-level fragments: 0 single, 1 start, 2 continue, 3 end
            if r.packet == 1 || r.packet == 2 {
                want = self.next_label();
                self.ch.send(&avctp(want, &vendor(CONTROL, REQUEST_CONTINUING, &[pdu])))?;
                continue;
            }
            return Ok(Some(whole));
        }
    }

    fn subscribe(&mut self) -> io::Result<()> {
        for ev in [EV_TRACK, EV_SETTINGS, EV_STATUS] {
            if self.events.contains(&ev) && !self.notify_labels.iter().any(|(_, e)| *e == ev) {
                let label = self.next_label();
                self.notify_labels.push((label, ev));
                self.ch.send(&avctp(label, &vendor(NOTIFY, REGISTER_NOTIFICATION, &[ev, 0, 0, 0, 0])))?;
            }
        }
        Ok(())
    }

    /// Runs until the phone goes away or `next_command` says stop. `emit` gets every change.
    pub fn run(mut self, mut next_command: impl FnMut(Duration) -> Option<Command>, mut emit: impl FnMut(Event)) -> io::Result<()> {
        if let Some(c) = self.request(STATUS, GET_CAPABILITIES, &[3])? { self.events = c.get(2..).unwrap_or(&[]).to_vec(); }
        if let Some(l) = self.request(STATUS, LIST_SETTINGS, &[])? { self.settings = l.get(1..).unwrap_or(&[]).to_vec(); }
        let mut polls = 0u32;
        loop {
            self.subscribe()?;
            if std::mem::take(&mut self.refresh_song) { self.read_song(&mut emit)?; }
            if std::mem::take(&mut self.refresh_settings) { self.read_settings(&mut emit)?; }
            if let Some(p) = self.request(STATUS, GET_PLAY_STATUS, &[])? {
                if p.len() >= 9 {
                    let dur = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
                    let pos = u32::from_be_bytes([p[4], p[5], p[6], p[7]]);
                    // 0xFFFFFFFF means the player gives no position
                    let known = pos != u32::MAX;
                    let playing = if known { self.motion.feed(pos, p[8] == 1, Instant::now()) } else { p[8] == 1 };
                    let dur = if dur == u32::MAX || dur == 0 { self.song.duration_ms } else { dur };
                    emit(Event::Position(if known { pos } else { 0 }, dur, playing));
                }
            }
            polls += 1;
            // Notifications can be lost when the link hiccups; re-reading the song is cheap.
            if polls % 6 == 0 { self.refresh_song = true; }
            match next_command(Duration::from_millis(500)) {
                Some(Command::Stop) => return Ok(()),
                Some(Command::Set { attr, value }) => {
                    self.request(CONTROL, SET_SETTING, &[1, attr, value])?;
                    self.refresh_settings = true;
                }
                Some(Command::Expect { playing }) => self.motion.assume(playing),
                None => {}
            }
        }
    }

    fn read_song(&mut self, emit: &mut impl FnMut(Event)) -> io::Result<()> {
        // identifier 0 = playing; title, artist, album, length, cover handle
        let mut q = vec![0u8; 8];
        q.push(5);
        for id in [1u32, 2, 3, 7, 8] { q.extend_from_slice(&id.to_be_bytes()); }
        let r = match self.request(STATUS, GET_ATTRIBUTES, &q)? {
            Some(r) => Some(r),
            None => {
                // phones older than AVRCP 1.6 reject the cover attribute
                let mut q = vec![0u8; 8];
                q.push(4);
                for id in [1u32, 2, 3, 7] { q.extend_from_slice(&id.to_be_bytes()); }
                self.request(STATUS, GET_ATTRIBUTES, &q)?
            }
        };
        if let Some(r) = r {
            let s = parse_attributes(&r);
            if s != self.song { self.song = s.clone(); emit(Event::Song(s)); }
        }
        Ok(())
    }

    fn read_settings(&mut self, emit: &mut impl FnMut(Event)) -> io::Result<()> {
        let have: Vec<u8> = [SETTING_REPEAT, SETTING_SHUFFLE].into_iter().filter(|a| self.settings.contains(a)).collect();
        if have.is_empty() { return Ok(()); }
        let mut q = vec![have.len() as u8];
        q.extend(&have);
        if let Some(r) = self.request(STATUS, GET_SETTING, &q)? {
            let (mut shuffle, mut repeat) = (None, None);
            for pair in r.get(1..).unwrap_or(&[]).chunks_exact(2) {
                match pair[0] { SETTING_REPEAT => repeat = Some(pair[1]), SETTING_SHUFFLE => shuffle = Some(pair[1] != 1), _ => {} }
            }
            emit(Event::Settings { shuffle, repeat });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::sync::{Arc, Mutex};
    const RSP_REJECTED: u8 = 0xA;

    fn pair() -> (Channel, Channel) {
        let mut f = [0; 2];
        assert_eq!(unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET, 0, f.as_mut_ptr()) }, 0);
        unsafe { (Channel::from_fd(OwnedFd::from_raw_fd(f[0])), Channel::from_fd(OwnedFd::from_raw_fd(f[1]))) }
    }

    /// Behaves like Android talking to a device that is not the active speaker.
    fn fake_phone(ch: Channel, playing: Arc<Mutex<(bool, u32, &'static str)>>) {
        let mut buf = [0u8; 1024];
        let mut pending: Option<Vec<u8>> = None;
        while let Ok(n) = ch.recv(&mut buf) {
            let b = &buf[..n];
            let label = b[0] >> 4;
            let body = &b[3..];
            let reply = |ctype: u8, pdu: u8, packet: u8, params: &[u8]| {
                let mut v = vendor(ctype, pdu, params);
                v[7] = packet;
                let mut f = avctp(label, &v);
                f[0] |= 2;
                f
            };
            let r = parse_vendor(body).unwrap();
            let mut st = playing.lock().unwrap();
            let out = match r.pdu {
                GET_CAPABILITIES => reply(RSP_STABLE, r.pdu, 0, &[3, 2, EV_STATUS, EV_TRACK]),
                LIST_SETTINGS => reply(RSP_STABLE, r.pdu, 0, &[1, SETTING_SHUFFLE]),
                GET_SETTING => reply(RSP_STABLE, r.pdu, 0, &[1, SETTING_SHUFFLE, 1]),
                REGISTER_NOTIFICATION => reply(RSP_INTERIM, r.pdu, 0, &[r.params[0], 2]),
                GET_ATTRIBUTES if r.params[8] == 5 => reply(RSP_REJECTED, r.pdu, 0, &[1]),
                GET_ATTRIBUTES => {
                    let mut p = vec![4u8];
                    for (id, v) in [(1u32, st.2), (2, "The Paper Kites Club"), (3, "Sea Glass"), (7, "201000")] {
                        p.extend(id.to_be_bytes()); p.extend([0, 0x6A]); p.extend((v.len() as u16).to_be_bytes()); p.extend(v.as_bytes());
                    }
                    // split at the AVRCP level to exercise continuation
                    let (a, z) = p.split_at(20);
                    pending = Some(z.to_vec());
                    reply(RSP_STABLE, r.pdu, 1, a)
                }
                REQUEST_CONTINUING => reply(RSP_STABLE, GET_ATTRIBUTES, 3, &pending.take().unwrap()),
                GET_PLAY_STATUS => {
                    if st.0 { st.1 += 500; }
                    let mut p = 201000u32.to_be_bytes().to_vec();
                    p.extend(st.1.to_be_bytes());
                    p.push(2); // always "paused", exactly as Android reports it to us
                    reply(RSP_STABLE, r.pdu, 0, &p)
                }
                _ => reply(RSP_REJECTED, r.pdu, 0, &[0]),
            };
            if ch.send(&out).is_err() { break; }
        }
    }

    #[test]
    fn reads_song_and_infers_playing_from_position() {
        let (a, b) = pair();
        let state = Arc::new(Mutex::new((true, 1000, "Harbor Lights")));
        let s2 = state.clone();
        std::thread::spawn(move || fake_phone(b, s2));
        let events = Arc::new(Mutex::new(Vec::new()));
        let (e2, mut n) = (events.clone(), 0);
        let s3 = state.clone();
        Client::new(a).unwrap().run(
            move |d| { std::thread::sleep(d); n += 1; if n == 4 { s3.lock().unwrap().0 = false; } (n == 9).then_some(Command::Stop) },
            move |e| e2.lock().unwrap().push(e),
        ).unwrap();
        let ev = events.lock().unwrap();
        assert!(ev.contains(&Event::Song(Song { title: "Harbor Lights".into(), artist: "The Paper Kites Club".into(), album: "Sea Glass".into(), duration_ms: 201000, art_handle: String::new() })), "{ev:?}");
        assert!(ev.contains(&Event::Settings { shuffle: Some(false), repeat: None }));
        let play: Vec<bool> = ev.iter().filter_map(|e| if let Event::Position(_, _, p) = e { Some(*p) } else { None }).collect();
        assert!(play[2] && play[3], "should be playing while position moves: {play:?}");
        assert!(!play.last().unwrap(), "should stop once position is still: {play:?}");
    }

    #[test]
    fn a_late_answer_is_no_reason_to_hang_up() {
        let (a, b) = pair();
        let state = Arc::new(Mutex::new((true, 1000, "Harbor Lights")));
        std::thread::spawn(move || {
            // the first question gets nothing at all, and the next ones are answered
            let _ = b.recv(&mut [0u8; 1024]);
            fake_phone(b, state)
        });
        let c = Client::new(a).unwrap();
        c.ch.set_timeout(Duration::from_millis(50)).unwrap();
        let (mut n, mut songs) = (0, 0);
        c.run(|_| { n += 1; (n == 2).then_some(Command::Stop) }, |e| songs += matches!(e, Event::Song(_)) as i32).unwrap();
        assert_eq!(songs, 1);
    }

    #[test]
    fn a_phone_that_says_nothing_is_given_up() {
        let (a, _b) = pair();
        let c = Client::new(a).unwrap();
        c.ch.set_timeout(Duration::from_millis(5)).unwrap();
        assert_eq!(c.run(|_| None, |_| {}).unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn motion_ignores_seeks_when_paused() {
        let t = Instant::now();
        let mut m = Motion::default();
        m.feed(10_000, false, t);
        assert!(!m.feed(60_000, false, t + Duration::from_millis(500)), "a jump is a seek, not play");
        assert!(m.feed(60_500, false, t + Duration::from_millis(1000)));
        assert!(m.feed(60_500, false, t + Duration::from_millis(1500)), "one still poll is not a pause");
        assert!(!m.feed(60_500, false, t + Duration::from_millis(2000)));
    }

    #[test]
    fn truncated_attributes_do_not_panic() {
        for n in 0..20 { let _ = parse_attributes(&[4, 0, 0, 0, 1, 0, 0x6A, 0, 50, b'H', b'i'][..n.min(11)]); }
    }
}
