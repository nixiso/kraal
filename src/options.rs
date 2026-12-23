//! Command-line switches. Everything a user needs is in the tray menu.

use std::path::PathBuf;

pub const USAGE: &str = "usage: kraal [--data-folder PATH]";

#[derive(Clone, Debug)]
pub struct Options {
    /// Where the settings and layout are saved.
    pub data_folder: PathBuf,
    /// The name of the "Start with Windows" entry. Debug builds can change it,
    /// so tests never touch the real one.
    pub startup_name: String,
    /// Debug builds only: act as if the display had this DPI.
    pub pretend_dpi: Option<u32>,
    /// Debug builds only: use a window of this class in place of the real
    /// desktop, so an Explorer restart can be rehearsed without one.
    pub stand_in_desktop: Option<String>,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let app_data = std::env::var_os("APPDATA").ok_or("the APPDATA variable is not set")?;
        let mut options = Self {
            data_folder: PathBuf::from(app_data).join("Kraal"),
            startup_name: "Kraal".to_owned(),
            pretend_dpi: None,
            stand_in_desktop: None,
        };
        while let Some(name) = args.next() {
            let value = args.next().ok_or(USAGE)?;
            match name.as_str() {
                "--data-folder" => options.data_folder = PathBuf::from(value),
                "--startup-name" if cfg!(debug_assertions) => options.startup_name = value,
                "--pretend-dpi" if cfg!(debug_assertions) => {
                    options.pretend_dpi = Some(value.parse().map_err(|_| USAGE)?);
                }
                "--stand-in-desktop" if cfg!(debug_assertions) => options.stand_in_desktop = Some(value),
                _ => return Err(USAGE.to_owned()),
            }
        }
        Ok(options)
    }
}
