//! ThingRevived: a native music screen for the Spotify Car Thing.
#![allow(dead_code)]
mod app;
mod art;
mod bt;
mod device;
mod input;
#[cfg(target_arch = "aarch64")]
mod kms;
mod link;
mod lyrics;
mod models;
mod net;
mod pace;
mod perf;
mod radar;
mod settings;
#[cfg(feature = "shots")]
mod shots;
mod spotify;
mod update;
mod weather;

slint::include_modules!();

/// Pixels of the panel for one unit in app/ui. The panel is small and seen from a distance, so
/// everything is drawn larger; the window there is 800 by 480 divided by this.
pub const SCALE: f32 = 1.25;

fn main() {
    #[cfg(feature = "shots")]
    return shots::run();
    #[cfg(not(feature = "shots"))]
    {
        #[cfg(target_arch = "aarch64")]
        kms::Kms::install().expect("no display");
        let w = MainWindow::new().expect("no display");
        app::start(&w, true);
        input::start(|i| app::ui(move |s| s.input(i)));
        // the service manager marks this boot good once the first picture is up
        slint::Timer::single_shot(std::time::Duration::from_millis(500), || { let _ = std::fs::write("/run/thingrevived/ready", "1"); });
        // and `start` keeps an update that lasts this long
        slint::Timer::single_shot(std::time::Duration::from_secs(15), update::settled);
        w.run().expect("display lost");
    }
}
