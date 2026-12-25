//! The Car Thing itself: backlight, light sensor and system actions.
use std::process::Command;

const LIGHT: &str = "/sys/bus/iio/devices/iio:device0/in_intensity0_raw";

fn backlight() -> Option<std::path::PathBuf> { std::fs::read_dir("/sys/class/backlight").ok()?.flatten().next().map(|e| e.path()) }

/// Share of full panel power for a chosen percentage. Eyes judge brightness on a curve, so it is squared.
pub fn chosen(percent: i32) -> f32 { let p = percent.clamp(1, 100) as f32 / 100.0; (p * p).max(0.01) }

/// Share of full panel power for a light reading, on the log curve yocto-superbird measured:
/// a tenth in the dark, full at a bright window (about 1500 counts).
pub fn from_light(raw: f32) -> f32 {
    if raw <= 3.0 { return 0.1; }
    0.1 + 0.9 * ((1.0 + raw).log10() / 1501f32.log10()).clamp(0.0, 1.0)
}

#[derive(Default)]
pub struct Screen { shown: f32, written: i32 }
impl Screen {
    /// The sensor's own defaults are nearly blind to room light.
    pub fn prepare() {
        let d = std::path::Path::new(LIGHT).parent().unwrap();
        let _ = std::fs::write(d.join("in_intensity0_integration_time"), "0.100");
        let _ = std::fs::write(d.join("in_intensity0_calibscale"), "16");
    }
    pub fn light() -> Option<f32> { std::fs::read_to_string(LIGHT).ok()?.trim().parse().ok() }
    /// Call a few times a second; glides rather than jumps.
    pub fn step(&mut self, target: f32) {
        if self.shown == 0.0 { self.shown = target; }
        let d = target - self.shown;
        self.shown = if d.abs() < 0.01 { target } else { self.shown + d * 0.15 };
        let Some(dir) = backlight() else { return };
        let max = std::fs::read_to_string(dir.join("max_brightness")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(160);
        let l = ((self.shown * max as f32).round() as i32).clamp(1, max);
        if l != self.written && std::fs::write(dir.join("brightness"), l.to_string()).is_ok() { self.written = l; }
    }
}

/// Runs a helper that ships in the image; quietly does nothing elsewhere.
pub fn helper(name: &str, args: &[&str]) -> Option<String> {
    let p = std::path::Path::new("/usr/lib/thingrevived").join(name);
    if !p.exists() { return None; }
    let o = Command::new(p).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
/// There is no clock that runs while the power is off, so the phone app brings the time.
pub fn set_time(ms: i64) {
    let off = jiff::Timestamp::now().as_millisecond() - ms;
    if ms < 1_780_000_000_000 || off.abs() < 1500 { return; }
    let t = libc::timespec { tv_sec: (ms / 1000) as _, tv_nsec: (ms % 1000 * 1_000_000) as _ };
    if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &t) } != 0 { eprintln!("clock: {}", std::io::Error::last_os_error()); }
}
pub fn restart() { let _ = Command::new("systemctl").arg("reboot").spawn(); }
pub fn power_off() { let _ = Command::new("systemctl").arg("poweroff").spawn(); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness() {
        assert_eq!((chosen(100), chosen(50)), (1.0, 0.25));
        assert!(from_light(0.0) == 0.1 && from_light(5000.0) == 1.0 && from_light(40.0) < from_light(400.0));
    }
}
