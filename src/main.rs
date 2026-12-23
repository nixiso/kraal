//! Kraal shows folders as translucent panels on the desktop.
//! See `docs/kraal-spec.md`. So far: one fence, one test folder.

// Release builds have no console. Debug builds keep it, for the log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod display;
mod fence_window;
mod grid_overlay;
mod layout_storage;
mod options;
mod shell_view;
mod snapping;
mod test_folder;
mod tray;

fn main() {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();

    let result = options::Options::parse(std::env::args().skip(1))
        .and_then(|options| app::run(options).map_err(|error| error.to_string()));
    if let Err(message) = result {
        tracing::error!("{message}");
        std::process::exit(1);
    }
}
