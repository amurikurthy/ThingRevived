//! The Car Thing's own microphones, through the kernel's sound interface.
//!
//! They are open only while the microphone key on the keyboard is lit. What they hear goes to the phone app over
//! Bluetooth in small pieces, is turned into words there, and is kept on neither side.
use std::fs::{File, OpenOptions};
use std::io::{Error, Result};
use std::os::fd::AsRawFd;

pub const RATE: u32 = 16_000;
/// Two of the four microphones.
const CHANNELS: usize = 2;

/// struct snd_pcm_hw_params: three masks, then five spare ones, twelve ranges, nine spare ones, and the rest.
#[repr(C)]
struct Params { flags: u32, masks: [[u32; 8]; 3], spare: [[u32; 8]; 5], ranges: [[u32; 3]; 12], spare2: [[u32; 3]; 9], ask: u32, changed: u32, info: u32, bits: u32, num: u32, den: u32, fifo: u64, reserved: [u8; 64] }
#[repr(C)]
struct Frames { done: i64, to: *mut i32, count: u64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct Id { num: u32, iface: i32, device: u32, sub: u32, name: [u8; 44], index: u32 }
#[repr(C)]
struct Info { id: Id, kind: i32, access: u32, count: u32, owner: i32, items: u32, item: u32, text: [u8; 64], names: u64, long: u32, rest: [u8; 44], reserved: [u8; 64] }
#[repr(C)]
struct Setting { id: Id, indirect: u32, pad: u32, item: [u32; 256], reserved: [u8; 128] }

const fn code(dir: u32, kind: u8, nr: u32, size: usize) -> u32 { dir << 30 | (size as u32) << 16 | (kind as u32) << 8 | nr }
const PARAMS: u32 = code(3, b'A', 0x11, size_of::<Params>());
const PREPARE: u32 = code(0, b'A', 0x40, 0);
const DROP: u32 = code(0, b'A', 0x43, 0);
const READ: u32 = code(2, b'A', 0x51, size_of::<Frames>());
const INFO: u32 = code(3, b'U', 0x11, size_of::<Info>());
const WRITE: u32 = code(3, b'U', 0x13, size_of::<Setting>());
const _: () = assert!(size_of::<Params>() == 608 && size_of::<Info>() == 272 && size_of::<Setting>() == 1224);

fn call<T>(f: &File, what: u32, with: *mut T) -> Result<()> { if unsafe { libc::ioctl(f.as_raw_fd(), what as _, with) } < 0 { Err(Error::last_os_error()) } else { Ok(()) } }

/// Sends the microphones, input 4 of the recorder, to where the app reads. On other sound hardware there is
/// nothing to choose.
fn choose() -> Result<()> {
    let f = OpenOptions::new().read(true).write(true).open("/dev/snd/controlC0")?;
    let mut id = Id { num: 0, iface: 2, device: 0, sub: 0, name: [0; 44], index: 0 };
    id.name[..15].copy_from_slice(b"TODDR_A SRC SEL");
    let mut i: Info = unsafe { std::mem::zeroed() };
    i.id = id;
    if call(&f, INFO, &mut i).is_err() { return Ok(()); }
    for n in 0..i.items {
        i.item = n;
        call(&f, INFO, &mut i)?;
        if i.text.starts_with(b"IN 4\0") {
            let mut s: Setting = unsafe { std::mem::zeroed() };
            (s.id, s.item[0]) = (i.id, n);
            return call(&f, WRITE, &mut s);
        }
    }
    Ok(())
}

pub struct Mic { pcm: File, base: [f32; CHANNELS], gain: f32 }
impl Mic {
    pub fn open() -> Result<Self> {
        // the tests have no microphone, but a tone
        #[cfg(feature = "shots")]
        return Ok(Self { pcm: File::open("/dev/null")?, base: [0.0; CHANNELS], gain: 16.0 });
        #[cfg(not(feature = "shots"))]
        Self::really_open()
    }
    #[cfg_attr(feature = "shots", allow(dead_code))]
    fn really_open() -> Result<Self> {
        choose()?;
        let pcm = OpenOptions::new().read(true).open("/dev/snd/pcmC0D0c")?;
        let mut p: Params = unsafe { std::mem::zeroed() };
        for m in &mut p.masks { m[..].fill(u32::MAX); }
        for r in &mut p.ranges { *r = [0, u32::MAX, 0]; }
        // read in turn, 32 bits a sample
        for (i, v) in [(0, 3), (1, 10)] { p.masks[i] = [0; 8]; p.masks[i][0] = 1 << v; }
        let mut range = |i: usize, lo: u32, hi: u32| p.ranges[i - 8] = [lo, hi, if lo == hi { 4 } else { 0 }];
        range(10, CHANNELS as u32, CHANNELS as u32);
        range(11, RATE, RATE);
        // a piece is between 16 and 64 ms, and there is room for a few
        range(13, 256, 1024);
        range(17, 4096, 16_384);
        p.ask = u32::MAX;
        call(&pcm, PARAMS, &mut p)?;
        call(&pcm, PREPARE, std::ptr::null_mut::<u8>())?;
        Ok(Self { pcm, base: [0.0; CHANNELS], gain: 16.0 })
    }
    /// The next tenth of a second, as loud as speech should be, and how loud it was (0 to 1).
    pub fn hear(&mut self) -> Result<(Vec<i16>, f32)> {
        const N: usize = RATE as usize / 10;
        let mut raw = [0i32; N * CHANNELS];
        #[cfg(feature = "shots")]
        {
            for (i, s) in raw.iter_mut().enumerate() { *s = ((i as f32 * 0.17).sin() * 2e7) as i32; }
            std::thread::sleep(std::time::Duration::from_millis(100));
            return Ok(level(&raw, &mut self.base, &mut self.gain));
        }
        #[cfg(not(feature = "shots"))]
        {
        let mut have = 0;
        while have < N {
            let mut f = Frames { done: 0, to: raw[have * CHANNELS..].as_mut_ptr(), count: (N - have) as u64 };
            match call(&self.pcm, READ, &mut f) {
                Ok(()) => have += f.done as usize,
                // it was not read for too long, so it starts again
                Err(e) if e.raw_os_error() == Some(libc::EPIPE) => call(&self.pcm, PREPARE, std::ptr::null_mut::<u8>())?,
                Err(e) if e.raw_os_error() == Some(libc::EINTR) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(level(&raw, &mut self.base, &mut self.gain))
        }
    }
}
/// The sound as text for a message: 16 bits a sample, low byte first, in base 64.
pub fn text(sound: &[i16]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let b: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut t = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { t.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); }
    }
    t
}

/// Listens for three seconds and says how loud it was, to see that the microphones work (docs/USB.md).
pub fn check() {
    match Mic::open() {
        Ok(mut m) => for _ in 0..30 { match m.hear() { Ok((_, loud)) => eprintln!("mic: {:3.0} of 100, made {:.0} times louder", loud * 100.0, m.gain), Err(e) => return eprintln!("mic: {e}") } },
        Err(e) => eprintln!("mic: can't be opened: {e}"),
    }
}
impl Drop for Mic { fn drop(&mut self) { let _ = call(&self.pcm, DROP, std::ptr::null_mut::<u8>()); } }

/// Mixes the microphones, takes away what doesn't change, and brings quiet speech up. These microphones give
/// about a hundredth of the full range for someone who speaks half a metre away.
fn level(raw: &[i32], base: &mut [f32; CHANNELS], gain: &mut f32) -> (Vec<i16>, f32) {
    let mut v: Vec<f32> = raw.chunks_exact(CHANNELS).map(|c| {
        let mut sum = 0.0;
        for (s, b) in c.iter().zip(base.iter_mut()) { let s = *s as f32 / i32::MAX as f32; *b += (s - *b) * 0.02; sum += s - *b; }
        sum / CHANNELS as f32
    }).collect();
    let peak = v.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    // down at once, up slowly, and not so far that an empty room roars
    let want = (0.5 / peak.max(1e-6)).clamp(1.0, 64.0);
    *gain = if want < *gain { want } else { *gain + (want.min(*gain * 1.5) - *gain) * 0.2 };
    for s in &mut v { *s *= *gain; }
    let loud = (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt();
    (v.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect(), (loud * 4.0).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_text() {
        assert_eq!(text(&[i16::from_le_bytes(*b"Ma"), i16::from_le_bytes(*b"ny")]), "TWFueQ==");
        assert_eq!(text(&[i16::from_le_bytes(*b"li"), i16::from_le_bytes(*b"gh"), i16::from_le_bytes(*b"t ")]), "bGlnaHQg");
        assert_eq!(text(&[0; 1600]).len(), 4268);
    }
    #[test]
    fn quiet_speech_is_brought_up_and_loud_isnt_cut() {
        let tone = |a: f32, from: usize| -> Vec<i32> { (0..1600).flat_map(|i| { let s = ((((from + i) as f32 * 0.17).sin() * a + 0.05) * i32::MAX as f32) as i32; [s; CHANNELS] }).collect() };
        let (mut base, mut gain) = ([0.0; CHANNELS], 16.0);
        let mut peak = 0;
        for t in 0..40 { peak = level(&tone(0.01, t * 1600), &mut base, &mut gain).0.iter().map(|s| s.unsigned_abs()).max().unwrap(); }
        assert!((10_000..20_000).contains(&peak), "{peak}");
        let loud = level(&tone(0.6, 0), &mut base, &mut gain).0.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((10_000..25_000).contains(&loud), "{loud}");
    }
}
