//! Command-line switches. Most become tray menu settings in milestone 4.

use std::path::PathBuf;

pub const USAGE: &str = "usage: kraal [--opacity 20..100] [--grid 5..200] \
[--default-folder PATH] [--data-folder PATH]";

#[derive(Clone, Debug)]
pub struct Options {
    pub opacity_percent: u8,
    /// In logical pixels.
    pub grid_spacing: u32,
    /// Where new fences get their folders.
    pub default_folder: PathBuf,
    /// Where the layout is saved.
    pub data_folder: PathBuf,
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
            opacity_percent: 85,
            grid_spacing: 40,
            default_folder: PathBuf::from(r"D:\GoogleDrive\Desktop Portals"),
            data_folder: PathBuf::from(app_data).join("Kraal"),
            pretend_dpi: None,
            stand_in_desktop: None,
        };
        while let Some(name) = args.next() {
            let value = args.next().ok_or(USAGE)?;
            match name.as_str() {
                "--opacity" => options.opacity_percent = number(&value, 20, 100)? as u8,
                "--grid" => options.grid_spacing = number(&value, 5, 200)?,
                "--default-folder" => options.default_folder = PathBuf::from(value),
                "--data-folder" => options.data_folder = PathBuf::from(value),
                "--pretend-dpi" if cfg!(debug_assertions) => options.pretend_dpi = Some(number(&value, 96, 480)?),
                "--stand-in-desktop" if cfg!(debug_assertions) => options.stand_in_desktop = Some(value),
                _ => return Err(USAGE.to_owned()),
            }
        }
        Ok(options)
    }
}

fn number(text: &str, low: u32, high: u32) -> Result<u32, String> {
    let number = text.parse().ok().filter(|n| (low..=high).contains(n));
    number.ok_or_else(|| USAGE.to_owned())
}
