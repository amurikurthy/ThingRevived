//! Knob and buttons, read straight from the kernel on their own thread.
use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input { Knob(i32), Press(bool), Back, Preset(u8, bool), Top(bool) }

const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_HWHEEL: u16 = 6;
const REL_WHEEL: u16 = 8;
const REL_DIAL: u16 = 7;

/// `value` is 1 pressed, 0 released, 2 repeating.
pub fn decode(kind: u16, code: u16, value: i32) -> Option<Input> {
    match (kind, code, value) {
        (EV_REL, REL_HWHEEL | REL_WHEEL | REL_DIAL, v) => Some(Input::Knob(v)),
        (EV_KEY, 28, v @ (0 | 1)) => Some(Input::Press(v == 1)),
        (EV_KEY, 1, 1) => Some(Input::Back),
        (EV_KEY, 2..=5, v @ (0 | 1)) => Some(Input::Preset((code - 1) as u8, v == 1)),
        (EV_KEY, 50, v @ (0 | 1)) => Some(Input::Top(v == 1)),
        _ => None,
    }
}

fn is_touch(dev: &str) -> bool {
    // the touch screen belongs to the UI; everything with absolute axes is left alone
    std::fs::read_to_string(format!("/sys/class/input/{dev}/device/capabilities/abs")).map_or(false, |s| s.split_whitespace().any(|w| w != "0"))
}

pub fn start(on: impl Fn(Input) + Send + 'static) {
    std::thread::Builder::new().name("input".into()).spawn(move || {
        // ahead of network and decoding work, so a turn of the knob is never queued behind them
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -10); }
        loop {
            let mut files: Vec<File> = std::fs::read_dir("/dev/input").into_iter().flatten().flatten()
                .filter(|e| { let n = e.file_name().to_string_lossy().to_string(); n.starts_with("event") && !is_touch(&n) })
                .filter_map(|e| File::open(e.path()).ok()).collect();
            if files.is_empty() { std::thread::sleep(std::time::Duration::from_secs(1)); continue; }
            let mut polls: Vec<libc::pollfd> = files.iter().map(|f| libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
            'read: loop {
                if unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as _, -1) } < 0 { break; }
                let mut knob = 0;
                for (p, f) in polls.iter().zip(files.iter_mut()) {
                    if p.revents & (libc::POLLERR | libc::POLLHUP) != 0 { break 'read; }
                    if p.revents & libc::POLLIN == 0 { continue; }
                    let mut b = [0u8; 24 * 32];
                    let Ok(n) = f.read(&mut b) else { break 'read };
                    for e in b[..n].chunks_exact(24) {
                        let kind = u16::from_ne_bytes([e[16], e[17]]);
                        let code = u16::from_ne_bytes([e[18], e[19]]);
                        let value = i32::from_ne_bytes([e[20], e[21], e[22], e[23]]);
                        match decode(kind, code, value) { Some(Input::Knob(v)) => knob += v, Some(i) => on(i), None => {} }
                    }
                }
                if knob != 0 { on(Input::Knob(knob)); }
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        assert_eq!(decode(EV_REL, REL_HWHEEL, -1), Some(Input::Knob(-1)));
        assert_eq!(decode(EV_KEY, 2, 1), Some(Input::Preset(1, true)));
        assert_eq!(decode(EV_KEY, 5, 0), Some(Input::Preset(4, false)));
        assert_eq!(decode(EV_KEY, 50, 1), Some(Input::Top(true)));
        assert_eq!(decode(EV_KEY, 28, 0), Some(Input::Press(false)));
        assert_eq!(decode(EV_KEY, 2, 2), None);
        assert_eq!(decode(0, 0, 0), None);
    }
}
