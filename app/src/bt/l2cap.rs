//! Minimal L2CAP sockets. The kernel does the work; this only wraps the three calls we need.
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::Duration;

const AF_BLUETOOTH: i32 = 31;
const BTPROTO_L2CAP: i32 = 0;
const SOL_BLUETOOTH: i32 = 274;
const BT_SECURITY: i32 = 4;

#[repr(C)]
struct SockAddrL2 {
    family: u16,
    psm: u16,
    bdaddr: [u8; 6],
    cid: u16,
    bdaddr_type: u8,
}

/// "AA:BB:.." to the little-endian form the kernel wants.
pub fn parse_addr(s: &str) -> Option<[u8; 6]> {
    let mut out = [0u8; 6];
    let mut n = 0;
    for part in s.split(':') {
        if n == 6 { return None; }
        out[5 - n] = u8::from_str_radix(part, 16).ok()?;
        n += 1;
    }
    (n == 6).then_some(out)
}

pub fn format_addr(b: &[u8; 6]) -> String {
    b.iter().rev().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(":")
}

/// A connected, packet-preserving channel.
pub struct Channel(OwnedFd);

fn check(r: i32) -> io::Result<i32> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

fn socket() -> io::Result<OwnedFd> {
    let fd = check(unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, BTPROTO_L2CAP) })?;
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // medium: use the bonded link key and encrypt, never prompt
    let sec: [u8; 2] = [2, 0];
    check(unsafe { libc::setsockopt(fd.as_raw_fd(), SOL_BLUETOOTH, BT_SECURITY, sec.as_ptr().cast(), 2) })?;
    Ok(fd)
}

fn addr(psm: u16, bdaddr: [u8; 6]) -> SockAddrL2 {
    SockAddrL2 { family: AF_BLUETOOTH as u16, psm: psm.to_le(), bdaddr, cid: 0, bdaddr_type: 0 }
}

fn timeouts(fd: RawFd, d: Duration) -> io::Result<()> {
    let tv = libc::timeval { tv_sec: d.as_secs() as _, tv_usec: d.subsec_micros() as _ };
    for opt in [libc::SO_RCVTIMEO, libc::SO_SNDTIMEO] {
        check(unsafe { libc::setsockopt(fd, libc::SOL_SOCKET, opt, (&tv as *const libc::timeval).cast(), size_of::<libc::timeval>() as u32) })?;
    }
    Ok(())
}

impl Channel {
    pub fn connect(peer: [u8; 6], psm: u16) -> io::Result<Self> {
        let fd = socket()?;
        timeouts(fd.as_raw_fd(), Duration::from_secs(8))?;
        let a = addr(psm, peer);
        check(unsafe { libc::connect(fd.as_raw_fd(), (&a as *const SockAddrL2).cast(), size_of::<SockAddrL2>() as u32) })?;
        Ok(Self(fd))
    }
    /// Wraps any packet socket; the tests use a socketpair in place of a phone.
    #[cfg(test)]
    pub fn from_fd(fd: OwnedFd) -> Self { Self(fd) }
    pub fn set_timeout(&self, d: Duration) -> io::Result<()> { timeouts(self.0.as_raw_fd(), d) }
    pub fn try_clone(&self) -> io::Result<Self> { Ok(Self(self.0.try_clone()?)) }
    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { libc::recv(self.0.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
        if n < 0 { return Err(io::Error::last_os_error()); }
        if n == 0 { return Err(io::ErrorKind::ConnectionReset.into()); }
        Ok(n as usize)
    }
    pub fn send(&self, buf: &[u8]) -> io::Result<()> {
        let n = unsafe { libc::send(self.0.as_raw_fd(), buf.as_ptr().cast(), buf.len(), libc::MSG_NOSIGNAL) };
        if n < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
    pub fn shutdown(&self) { unsafe { libc::shutdown(self.0.as_raw_fd(), libc::SHUT_RDWR); } }
}

impl Read for Channel { fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { self.recv(b) } }
impl Write for Channel {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> { self.send(b).map(|_| b.len()) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

pub struct Listener(OwnedFd);
impl Listener {
    pub fn bind(psm: u16) -> io::Result<Self> {
        let fd = socket()?;
        let a = addr(psm, [0; 6]);
        check(unsafe { libc::bind(fd.as_raw_fd(), (&a as *const SockAddrL2).cast(), size_of::<SockAddrL2>() as u32) })?;
        check(unsafe { libc::listen(fd.as_raw_fd(), 2) })?;
        Ok(Self(fd))
    }
    pub fn accept(&self) -> io::Result<(Channel, String)> {
        let mut a = addr(0, [0; 6]);
        let mut len = size_of::<SockAddrL2>() as u32;
        let fd = check(unsafe { libc::accept4(self.0.as_raw_fd(), (&mut a as *mut SockAddrL2).cast(), &mut len, libc::SOCK_CLOEXEC) })?;
        Ok((Channel(unsafe { OwnedFd::from_raw_fd(fd) }), format_addr(&a.bdaddr)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_round_trip() {
        let a = parse_addr("A0:B1:C2:D3:E4:F5").unwrap();
        assert_eq!(a, [0xF5, 0xE4, 0xD3, 0xC2, 0xB1, 0xA0]);
        assert_eq!(format_addr(&a), "A0:B1:C2:D3:E4:F5");
        assert!(parse_addr("nope").is_none());
    }
}
