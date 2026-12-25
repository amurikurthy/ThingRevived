//! Getting things from the internet: through the phone app, or directly over a tether. Also the local
//! address of the tether.
use crate::link::{self, Trouble};
use serde_json::Value;
use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::OnceLock;
use std::time::Duration;
use ureq::Agent;

pub const USER_AGENT: &str = concat!("ThingRevived/", env!("CARGO_PKG_VERSION"));

pub fn agent() -> &'static Agent {
    static A: OnceLock<Agent> = OnceLock::new();
    A.get_or_init(|| {
        Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(6)))
            .timeout_global(Some(Duration::from_secs(20)))
            .max_idle_connections_per_host(3)
            .max_idle_age(Duration::from_secs(50))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build()
            .into()
    })
}

/// Lets the image test point one service at a stand-in. Unset on a real device.
pub fn base(var: &str, default: &str) -> String { std::env::var(var).unwrap_or_else(|_| default.into()) }

pub fn get_bytes_within(url: &str, limit: usize, secs: u64) -> Result<Vec<u8>, String> {
    let r = agent().get(url).config().timeout_global(Some(Duration::from_secs(secs))).build().call().map_err(|e| e.to_string())?;
    if r.status() != 200 { return Err(format!("status {}", r.status().as_u16())); }
    let mut v = Vec::new();
    r.into_body().into_reader().take(limit as u64 + 1).read_to_end(&mut v).map_err(|e| e.to_string())?;
    if v.len() > limit { return Err("too large".into()); }
    Ok(v)
}

/// One of the things the phone app knows how to get, by name, with the address to ask when there is a
/// tether and no app. Answers of the web keep their status, as in "status 404".
pub struct Want<'a> { pub name: &'a str, pub with: Value, pub url: String, pub secs: u64 }
impl Want<'_> {
    pub fn bytes(self, limit: usize) -> Result<Vec<u8>, String> {
        if let Some(l) = link::current() { return l.ask(self.name, self.with, self.secs + 4).map(|m| m.blob).map_err(plain); }
        get_bytes_within(&self.url, limit, self.secs)
    }
    pub fn json(self) -> Result<Value, String> {
        if let Some(l) = link::current() { return l.ask(self.name, self.with, self.secs + 4).map(|mut m| m.head["value"].take()).map_err(plain); }
        serde_json::from_slice(&get_bytes_within(&self.url, 4 << 20, self.secs)?).map_err(|e| e.to_string())
    }
}
fn plain(t: Trouble) -> String { match t { Trouble::Refused { code, .. } if code.starts_with("status ") => code, t => t.to_string() } }
/// There is a way to ask.
pub fn reachable() -> bool { link::current().is_some() || tether_ip().is_some() }

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() + 0 && s.is_char_boundary(i + 3) => match u8::from_str_radix(&s[i + 1..i + 3], 16) { Ok(v) => { out.push(v); i += 2; } Err(_) => out.push(b'%') },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into()
}

pub fn addresses() -> Vec<(String, Ipv4Addr)> {
    let mut v = Vec::new();
    unsafe {
        let mut p: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut p) != 0 { return v; }
        let mut a = p;
        while !a.is_null() {
            let i = &*a;
            if !i.ifa_addr.is_null() && (*i.ifa_addr).sa_family as i32 == libc::AF_INET {
                let s = &*(i.ifa_addr as *const libc::sockaddr_in);
                v.push((std::ffi::CStr::from_ptr(i.ifa_name).to_string_lossy().into(), Ipv4Addr::from(u32::from_be(s.sin_addr.s_addr))));
            }
            a = i.ifa_next;
        }
        libc::freeifaddrs(p);
    }
    v
}

/// The address our phone gave us. `THINGREVIVED_IFACE` names another interface in tests.
pub fn tether_ip() -> Option<Ipv4Addr> {
    let want = base("THINGREVIVED_IFACE", "bnep");
    addresses().into_iter().find(|(n, a)| n.starts_with(&want) && !a.is_link_local()).map(|x| x.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_coding() {
        let s = "Sigur Rós & co/50%";
        assert_eq!(decode(&encode(s)), s);
        assert_eq!(decode("a+b%2"), "a b%2");
        assert_eq!(decode("%zz"), "%zz");
    }
}
