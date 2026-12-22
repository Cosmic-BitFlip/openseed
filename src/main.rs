//! OpenSeed — a pure Wayland Rust rewrite of Snapseed with a Noctil dark OLED UI.
//!
//! wgpu-hal's GLES backend references ANativeWindow_setBuffersGeometry on Android,
//! so make sure libandroid is linked even though we never call it directly.
#[cfg(target_os = "android")]
#[link(name = "android")]
extern "C" {}

mod app;
mod camera;
mod extra;
mod exif;
mod filters;
mod icons;
mod renderer;
mod steps;
mod text;
mod theme;
mod ui;
mod window;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .format_timestamp_millis()
        .init();
    let initial = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Err(e) = app::App::run(initial) {
        eprintln!("openseed: fatal: {e}");
        std::process::exit(1);
    }
}
