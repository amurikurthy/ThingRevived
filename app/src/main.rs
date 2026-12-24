//! ThingRevived: a native music screen for the Spotify Car Thing.
#![allow(dead_code)]
mod app;
mod art;
mod bt;
mod device;
mod input;
mod lyrics;
mod models;
mod net;
mod perf;
mod settings;
#[cfg(feature = "shots")]
mod shots;
mod spotify;
mod weather;

slint::include_modules!();

fn main() {
    #[cfg(feature = "shots")]
    return shots::run();
    #[cfg(not(feature = "shots"))]
    {
        let w = MainWindow::new().expect("no display");
        perf::attach(w.window());
        app::start(&w, true);
        input::start(|i| app::ui(move |s| s.input(i)));
        // the service manager marks this boot good once the first picture is up
        slint::Timer::single_shot(std::time::Duration::from_millis(500), || { let _ = std::fs::write("/run/thingrevived/ready", "1"); });
        w.run().expect("display lost");
    }
}
