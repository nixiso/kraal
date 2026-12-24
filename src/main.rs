//! Kraal shows folders as translucent panels on the desktop.
//! See `docs/kraal-spec.md`.

// Release builds have no console. Debug builds keep it, for the log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod display;
mod fence_window;
mod folders;
mod grid_overlay;
mod json_file;
mod layout_storage;
mod menu;
mod options;
mod prompt;
mod rename_box;
mod settings;
mod shell_view;
mod snapping;
mod theme;
mod theme_files;
mod tray;

fn main() {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();

    let result = options::Options::parse(std::env::args().skip(1))
        .and_then(|options| app::run(options).map_err(|error| error.to_string()));
    if let Err(message) = result {
        // Release builds have no console, so the log alone would say nothing.
        prompt::warn(&format!("Kraal could not start.\n\n{message}"));
        std::process::exit(1);
    }
}
