//! ThingRevived: a native music screen for the Spotify Car Thing.
mod app;
mod art;
#[cfg(feature = "bench")]
mod bench;
mod bt;
mod device;
mod input;
mod keys;
#[cfg(target_arch = "aarch64")]
mod kms;
mod link;
mod lyrics;
mod models;
mod net;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
mod pace;
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
mod perf;
mod settings;
#[cfg(feature = "shots")]
mod fit;
#[cfg(feature = "shots")]
mod shots;
mod spotify;
mod touch;
mod glide;
mod tour;
mod update;
mod weather;

slint::include_modules!();

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--install-update") { std::process::exit(update::install()); }
    #[cfg(feature = "bench")]
    return bench::run();
    #[cfg(all(feature = "shots", not(feature = "bench")))]
    return shots::run();
    #[cfg(not(feature = "shots"))]
    {
        #[cfg(target_arch = "aarch64")]
        kms::Kms::install().expect("no display");
        let w = MainWindow::new().expect("no display");
        app::start(&w, true);
        input::start(app::input);
        // the service manager marks this boot good once the first picture is up
        slint::Timer::single_shot(std::time::Duration::from_millis(500), || { let _ = std::fs::write("/run/thingrevived/ready", "1"); });
        w.run().expect("display lost");
    }
}
