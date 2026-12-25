//! Everything the phone is used for: pairing, internet over its tether, song details, media keys.
pub mod avrcp;
pub mod hid;
pub mod l2cap;

use crate::net;
use avrcp::Command as Avrcp;
use l2cap::{parse_addr, Channel};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "/org/bluez/hci0";
const AGENT: &str = "/thingrevived/agent";
const UUID_HID: &str = "00001124-0000-1000-8000-00805f9b34fb";
const UUID_AVRCP_CT: &str = "0000110e-0000-1000-8000-00805f9b34fb";

#[derive(Debug, Clone)]
pub enum BtEvent {
    /// phone name, six digit code
    Confirm(String, String),
    PairingOver,
    /// a phone is paired (name), or none is
    Phone(Option<String>),
    Tether(bool),
    /// the phone is in reach, and its battery if it says
    Status(bool, Option<u8>),
    /// last tether problem, in words for the screen
    TetherNote(String),
    MediaLink(bool),
    Media(avrcp::Event),
}

type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

#[derive(Default)]
struct Shared { answer: Option<bool> }

struct Agent { tx: Sender<BtEvent>, shared: Arc<Mutex<Shared>>, conn: Connection }

impl Agent {
    async fn ask(&self, device: &ObjectPath<'_>, code: String) -> zbus::fdo::Result<()> {
        let name = device_name(self.conn.inner(), device).await;
        self.shared.lock().unwrap().answer = None;
        let _ = self.tx.send(BtEvent::Confirm(name, code));
        for _ in 0..600 {
            if let Some(yes) = self.shared.lock().unwrap().answer.take() {
                let _ = self.tx.send(BtEvent::PairingOver);
                return if yes { Ok(()) } else { Err(zbus::fdo::Error::AccessDenied("Rejected on the Car Thing".into())) };
            }
            async_io::Timer::after(Duration::from_millis(50)).await;
        }
        let _ = self.tx.send(BtEvent::PairingOver);
        Err(zbus::fdo::Error::TimedOut("No answer on the Car Thing".into()))
    }
}

async fn device_name(c: &zbus::Connection, path: &ObjectPath<'_>) -> String {
    async {
        let p = zbus::Proxy::new(c, BLUEZ, path.to_owned(), "org.bluez.Device1").await?;
        p.get_property::<String>("Alias").await
    }.await.unwrap_or_else(|_: zbus::Error| "your phone".into())
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn cancel(&self) { let _ = self.tx.send(BtEvent::PairingOver); }
    async fn request_confirmation(&self, device: ObjectPath<'_>, passkey: u32) -> zbus::fdo::Result<()> {
        self.ask(&device, format!("{:03} {:03}", passkey / 1000, passkey % 1000)).await
    }
    async fn request_authorization(&self, device: ObjectPath<'_>) -> zbus::fdo::Result<()> { self.ask(&device, "No code".into()).await }
    // Only bonded phones get this far.
    fn authorize_service(&self, _device: ObjectPath<'_>, _uuid: String) {}
}

/// BlueZ wants an object behind each registered record; the sockets are ours, so it does nothing.
struct Record;
#[zbus::interface(name = "org.bluez.Profile1")]
impl Record {
    fn release(&self) {}
    fn new_connection(&self, _device: ObjectPath<'_>, _fd: zbus::zvariant::OwnedFd, _props: HashMap<String, OwnedValue>) {}
    fn request_disconnection(&self, _device: ObjectPath<'_>) {}
}

/// Tells phones we are a media controller. Deliberately says nothing about being a speaker, so a
/// phone never sends its sound here.
fn avrcp_record() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" ?>
<record>
  <attribute id="0x0001"><sequence><uuid value="0x110e"/><uuid value="0x110f"/></sequence></attribute>
  <attribute id="0x0004"><sequence>
    <sequence><uuid value="0x0100"/><uint16 value="0x0017"/></sequence>
    <sequence><uuid value="0x0017"/><uint16 value="0x0104"/></sequence></sequence></attribute>
  <attribute id="0x0005"><sequence><uuid value="0x1002"/></sequence></attribute>
  <attribute id="0x0009"><sequence><sequence><uuid value="0x110e"/><uint16 value="0x0105"/></sequence></sequence></attribute>
  <attribute id="0x0100"><text value="ThingRevived display"/></attribute>
  <attribute id="0x0311"><uint16 value="0x0001"/></attribute>
</record>"#
}

#[derive(Clone)]
pub struct Bt {
    shared: Arc<Mutex<Shared>>,
    media: Arc<Mutex<Option<Sender<Avrcp>>>>,
    pub remote: hid::Remote,
    conn: Arc<Mutex<Option<Connection>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Phone { pub path: String, pub address: String, pub name: String, pub connected: bool,
    /// Phones that offer a battery service tell this. The other way to learn it is to pose as a hands-free
    /// kit, and then calls would come here, where there is no sound.
    pub battery: Option<u8> }

fn text(v: Option<&OwnedValue>) -> String { v.and_then(|v| <&str>::try_from(v).ok().map(String::from)).unwrap_or_default() }
fn flag(v: Option<&OwnedValue>) -> bool { v.and_then(|v| bool::try_from(v).ok()).unwrap_or(false) }

pub fn phones(c: &Connection) -> zbus::Result<Vec<Phone>> {
    let om = Proxy::new(c, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")?;
    let all: Managed = om.call("GetManagedObjects", &())?;
    let mut v: Vec<Phone> = all.iter().filter_map(|(p, i)| {
        let d = i.get("org.bluez.Device1")?;
        flag(d.get("Paired")).then(|| Phone { path: p.to_string(), address: text(d.get("Address")), name: text(d.get("Alias")), connected: flag(d.get("Connected")), battery: i.get("org.bluez.Battery1").and_then(|b| b.get("Percentage")).and_then(|v| u8::try_from(v).ok()) })
    }).collect();
    v.sort_by_key(|p| !p.connected);
    Ok(v)
}

/// Turns BlueZ's terse network errors into something to act on.
pub fn tether_hint(err: &str) -> &'static str {
    let e = err.to_lowercase();
    if e.contains("host is down") || e.contains("page-timeout") || e.contains("no route") { "Your phone is out of range or its Bluetooth is off" }
    else if e.contains("in progress") || e.contains("busy") { "Connecting to your phone" }
    else { "Turn on Bluetooth tethering on your phone" }
}

impl Bt {
    pub fn start(name: String, tx: Sender<BtEvent>) -> Self {
        let bt = Bt { shared: Default::default(), media: Default::default(), remote: Default::default(), conn: Default::default() };
        let b = bt.clone();
        std::thread::Builder::new().name("bt".into()).spawn(move || b.supervise(name, tx)).unwrap();
        bt
    }

    pub fn answer(&self, yes: bool) { self.shared.lock().unwrap().answer = Some(yes); }
    pub fn media(&self, c: Avrcp) { if let Some(t) = self.media.lock().unwrap().as_ref() { let _ = t.send(c); } }
    pub fn discoverable(&self, on: bool) {
        if let Some(c) = self.conn.lock().unwrap().as_ref() {
            if let Ok(p) = Proxy::new(c, BLUEZ, ADAPTER, "org.bluez.Adapter1") {
                let _ = p.set_property("Pairable", on);
                let _ = p.set_property("Discoverable", on);
            }
        }
    }
    pub fn forget_all(&self) {
        let g = self.conn.lock().unwrap();
        let Some(c) = g.as_ref() else { return };
        if let (Ok(list), Ok(a)) = (phones(c), Proxy::new(c, BLUEZ, ADAPTER, "org.bluez.Adapter1")) {
            for p in list { if let Ok(o) = ObjectPath::try_from(p.path) { let _: zbus::Result<()> = a.call("RemoveDevice", &(o,)); } }
        }
    }

    fn supervise(self, name: String, tx: Sender<BtEvent>) {
        loop {
            if let Err(e) = self.session(&name, &tx) { eprintln!("bluetooth: {e}"); }
            *self.conn.lock().unwrap() = None;
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    fn session(&self, name: &str, tx: &Sender<BtEvent>) -> zbus::Result<()> {
        let c = Connection::system()?;
        let adapter = Proxy::new(&c, BLUEZ, ADAPTER, "org.bluez.Adapter1")?;
        adapter.set_property("Powered", true)?;
        adapter.set_property("Alias", name)?;
        adapter.set_property("DiscoverableTimeout", 0u32)?;
        adapter.set_property("PairableTimeout", 0u32)?;

        c.object_server().at(AGENT, Agent { tx: tx.clone(), shared: self.shared.clone(), conn: c.clone() })?;
        let am = Proxy::new(&c, BLUEZ, "/org/bluez", "org.bluez.AgentManager1")?;
        let agent = ObjectPath::try_from(AGENT)?;
        am.call::<_, _, ()>("RegisterAgent", &(&agent, "DisplayYesNo"))?;
        am.call::<_, _, ()>("RequestDefaultAgent", &(&agent,))?;

        let pm = Proxy::new(&c, BLUEZ, "/org/bluez", "org.bluez.ProfileManager1")?;
        for (path, uuid, record) in [("/thingrevived/hid", UUID_HID, hid::sdp_record()), ("/thingrevived/avrcp", UUID_AVRCP_CT, avrcp_record().to_string())] {
            c.object_server().at(path, Record)?;
            let mut o: HashMap<&str, Value> = HashMap::new();
            o.insert("ServiceRecord", record.into());
            o.insert("Role", "server".into());
            o.insert("RequireAuthentication", false.into());
            o.insert("RequireAuthorization", false.into());
            o.insert("AutoConnect", false.into());
            pm.call::<_, _, ()>("RegisterProfile", &(ObjectPath::try_from(path)?, uuid, o))?;
        }
        if let Err(e) = self.remote.listen() { eprintln!("hid: {e}"); }

        *self.conn.lock().unwrap() = Some(c.clone());
        let mut known: Option<String> = Some("\u{0}".into());
        let mut up = None;
        let mut status = None;
        let mut wait = 1u64;
        let mut media_on: Option<String> = None;
        loop {
            let list = phones(&c)?;
            let first = list.first().map(|p| p.name.clone());
            if first != known {
                known = first.clone();
                let _ = tx.send(BtEvent::Phone(first.clone()));
                self.discoverable(first.is_none());
                wait = 1;
            }
            let s = list.first().map(|p| (p.connected, p.battery.filter(|_| p.connected)));
            if s != status { status = s; let (on, battery) = s.unwrap_or_default(); let _ = tx.send(BtEvent::Status(on, battery)); }
            let now = net::tether_ip().is_some();
            if Some(now) != up { up = Some(now); let _ = tx.send(BtEvent::Tether(now)); wait = 1; }
            for p in &list {
                let Ok(dev) = Proxy::new(&c, BLUEZ, p.path.as_str(), "org.bluez.Device1") else { continue };
                if !dev.get_property::<bool>("Trusted").unwrap_or(true) { let _ = dev.set_property("Trusted", true); }
                if !now {
                    let n = Proxy::new(&c, BLUEZ, p.path.as_str(), "org.bluez.Network1")?;
                    if !n.get_property::<bool>("Connected").unwrap_or(false) {
                        match n.call::<_, _, String>("Connect", &("nap",)) {
                            Ok(iface) => eprintln!("tether: {iface}"),
                            Err(e) => { let _ = tx.send(BtEvent::TetherNote(tether_hint(&e.to_string()).into())); }
                        }
                    }
                }
                if let Some(a) = parse_addr(&p.address) {
                    if dev.get_property::<bool>("Connected").unwrap_or(false) {
                        if !self.remote.connected() { if let Err(e) = self.remote.connect(a) { eprintln!("hid: {e}"); } }
                        let idle = self.media.lock().unwrap().is_none();
                        if idle || media_on.as_ref() != Some(&p.address) {
                            if idle { self.start_media(a, tx.clone()); media_on = Some(p.address.clone()); }
                        }
                        break; // one phone at a time
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(if now || list.is_empty() { 1 } else { wait }));
            wait = (wait * 2).min(8);
        }
    }

    fn start_media(&self, peer: [u8; 6], tx: Sender<BtEvent>) {
        let (cmd, rx): (Sender<Avrcp>, Receiver<Avrcp>) = channel();
        *self.media.lock().unwrap() = Some(cmd);
        let slot = self.media.clone();
        std::thread::Builder::new().name("avrcp".into()).spawn(move || {
            let r = Channel::connect(peer, avrcp::PSM_AVCTP).and_then(avrcp::Client::new).and_then(|cl| {
                let _ = tx.send(BtEvent::MediaLink(true));
                let t = tx.clone();
                cl.run(
                    |d| match rx.recv_timeout(d) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => None, Err(_) => Some(Avrcp::Stop) },
                    move |e| { let _ = t.send(BtEvent::Media(e)); },
                )
            });
            if let Err(e) = r { eprintln!("avrcp: {e}"); }
            let _ = tx.send(BtEvent::MediaLink(false));
            std::thread::sleep(Duration::from_secs(3)); // do not hammer a phone that said no
            *slot.lock().unwrap() = None;
        }).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hints() {
        assert!(tether_hint("org.bluez.Error.Failed: Host is down").contains("out of range"));
        assert!(tether_hint("org.bluez.Error.Failed: Connection refused").contains("tethering"));
    }
    #[test]
    fn never_claims_to_be_a_speaker() {
        // 0x110b is Audio Sink, 0x110a Audio Source: advertising either would pull the phone's sound here
        for r in [avrcp_record().to_string(), hid::sdp_record()] { assert!(!r.contains("0x110b") && !r.contains("0x110a") && !r.contains("0x110d")); }
    }
}
