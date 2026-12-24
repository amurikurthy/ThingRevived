//! The Car Thing as a Bluetooth media remote (HID consumer keys).
//!
//! Android and iOS act on these keys no matter which speaker is playing, which is exactly what a
//! device without a speaker needs. The descriptor has consumer controls only, so the phone keeps
//! showing its on-screen keyboard.
use super::l2cap::{Channel, Listener};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PSM_CONTROL: u16 = 0x11;
pub const PSM_INTERRUPT: u16 = 0x13;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u16)]
pub enum Key { Next = 0xB5, Previous = 0xB6, PlayPause = 0xCD, Mute = 0xE2, VolumeUp = 0xE9, VolumeDown = 0xEA }

/// Report 1: one 16-bit consumer usage.
pub const DESCRIPTOR: &[u8] = &[
    0x05, 0x0C, // Usage Page (Consumer)
    0x09, 0x01, // Usage (Consumer Control)
    0xA1, 0x01, // Collection (Application)
    0x85, 0x01, //   Report ID 1
    0x15, 0x00, //   Logical Minimum 0
    0x26, 0xFF, 0x03, // Logical Maximum 0x3FF
    0x19, 0x00, //   Usage Minimum 0
    0x2A, 0xFF, 0x03, // Usage Maximum 0x3FF
    0x75, 0x10, //   Report Size 16
    0x95, 0x01, //   Report Count 1
    0x81, 0x00, //   Input (Data, Array)
    0xC0,
];

pub fn sdp_record() -> String {
    let hex: String = DESCRIPTOR.iter().map(|b| format!("{b:02x}")).collect();
    format!(r#"<?xml version="1.0" encoding="UTF-8" ?>
<record>
  <attribute id="0x0001"><sequence><uuid value="0x1124"/></sequence></attribute>
  <attribute id="0x0004"><sequence>
    <sequence><uuid value="0x0100"/><uint16 value="0x0011"/></sequence>
    <sequence><uuid value="0x0011"/></sequence></sequence></attribute>
  <attribute id="0x0005"><sequence><uuid value="0x1002"/></sequence></attribute>
  <attribute id="0x0006"><sequence><uint16 value="0x656e"/><uint16 value="0x006a"/><uint16 value="0x0100"/></sequence></attribute>
  <attribute id="0x0009"><sequence><sequence><uuid value="0x1124"/><uint16 value="0x0101"/></sequence></sequence></attribute>
  <attribute id="0x000d"><sequence><sequence>
    <sequence><uuid value="0x0100"/><uint16 value="0x0013"/></sequence>
    <sequence><uuid value="0x0011"/></sequence></sequence></sequence></attribute>
  <attribute id="0x0100"><text value="ThingRevived remote"/></attribute>
  <attribute id="0x0201"><uint16 value="0x0111"/></attribute>
  <attribute id="0x0202"><uint8 value="0x0c"/></attribute>
  <attribute id="0x0203"><uint8 value="0x00"/></attribute>
  <attribute id="0x0204"><boolean value="false"/></attribute>
  <attribute id="0x0205"><boolean value="true"/></attribute>
  <attribute id="0x0206"><sequence><sequence><uint8 value="0x22"/><text encoding="hex" value="{hex}"/></sequence></sequence></attribute>
  <attribute id="0x0207"><sequence><sequence><uint16 value="0x0409"/><uint16 value="0x0100"/></sequence></sequence></attribute>
  <attribute id="0x020b"><uint16 value="0x0100"/></attribute>
  <attribute id="0x020d"><boolean value="true"/></attribute>
  <attribute id="0x020e"><boolean value="false"/></attribute>
</record>"#)
}

/// Data/input report, as sent on the interrupt channel.
fn report(usage: u16) -> [u8; 4] { let u = usage.to_le_bytes(); [0xA1, 0x01, u[0], u[1]] }

#[derive(Default)]
struct Link { control: Option<Channel>, interrupt: Option<Channel> }

#[derive(Clone, Default)]
pub struct Remote(Arc<Mutex<Link>>);

impl Remote {
    pub fn connected(&self) -> bool { self.0.lock().unwrap().interrupt.is_some() }

    pub fn press(&self, key: Key) -> bool {
        let mut l = self.0.lock().unwrap();
        let Some(ch) = l.interrupt.as_ref() else { return false };
        let ok = ch.send(&report(key as u16)).and_then(|_| ch.send(&report(0))).is_ok();
        if !ok { *l = Link::default(); }
        ok
    }

    /// Answers the few handshakes a phone sends on the control channel.
    fn serve_control(self, ch: Channel) {
        let _ = ch.set_timeout(Duration::from_secs(3600 * 24));
        let mut buf = [0u8; 256];
        loop {
            match ch.recv(&mut buf) {
                Ok(n) if n > 0 => {
                    let r: &[u8] = match buf[0] >> 4 {
                        0x4 => &[0xA1, 0x01, 0, 0],      // GET_REPORT: nothing pressed
                        0x6 => &[0xA0, 0x01],            // GET_PROTOCOL: report protocol
                        0x5 | 0x7 | 0x9 => &[0x00],      // SET_*: success
                        0x1 if buf[0] & 0xF == 5 => break, // virtual cable unplug
                        _ => &[0x03],                    // unsupported request
                    };
                    if ch.send(r).is_err() { break; }
                }
                _ => break,
            }
        }
        *self.0.lock().unwrap() = Link::default();
    }

    fn set_control(&self, ch: Channel) {
        if let Ok(reader) = ch.try_clone() {
            let me = self.clone();
            std::thread::Builder::new().name("hid-control".into()).stack_size(64 * 1024).spawn(move || me.serve_control(reader)).ok();
        }
        self.0.lock().unwrap().control = Some(ch);
    }

    /// The phone opens the channels itself right after pairing.
    pub fn listen(&self) -> io::Result<()> {
        for psm in [PSM_CONTROL, PSM_INTERRUPT] {
            let l = Listener::bind(psm)?;
            let me = self.clone();
            std::thread::Builder::new().name("hid-listen".into()).stack_size(64 * 1024).spawn(move || loop {
                match l.accept() {
                    Ok((ch, _)) if psm == PSM_CONTROL => me.set_control(ch),
                    Ok((ch, _)) => me.0.lock().unwrap().interrupt = Some(ch),
                    Err(_) => std::thread::sleep(Duration::from_secs(1)),
                }
            })?;
        }
        Ok(())
    }

    /// Later reconnects come from our side.
    pub fn connect(&self, peer: [u8; 6]) -> io::Result<()> {
        if self.connected() { return Ok(()); }
        let c = Channel::connect(peer, PSM_CONTROL)?;
        let i = Channel::connect(peer, PSM_INTERRUPT)?;
        self.set_control(c);
        self.0.lock().unwrap().interrupt = Some(i);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_layout() {
        assert_eq!(report(Key::VolumeUp as u16), [0xA1, 1, 0xE9, 0]);
        assert_eq!(report(0), [0xA1, 1, 0, 0]);
    }
    #[test]
    fn record_embeds_descriptor() { assert!(sdp_record().contains("050c0901a1018501")); }
}
