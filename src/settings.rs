//! What the settings file holds, free of Win32 calls.
//!
//! "Start with Windows" is not here: the registry entry is the setting.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::json_file::Versioned;
use crate::theme::Theme;

/// Settings missing from the file get their default values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    /// Where new fences get their folders.
    pub default_folder: PathBuf,
    pub theme: Theme,
    pub opacity_percent: u8,
    /// In logical pixels.
    pub grid_spacing: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: Self::VERSION,
            default_folder: PathBuf::from(r"D:\GoogleDrive\Desktop Portals"),
            theme: Theme::default(),
            opacity_percent: 85,
            grid_spacing: 40,
        }
    }
}

impl Versioned for Settings {
    const VERSION: u32 = 1;
}

impl Settings {
    /// Brings numbers typed into the file by hand into a usable range. A fence
    /// with an opacity of 0 could not be seen or clicked.
    pub fn within_limits(mut self) -> Self {
        self.opacity_percent = self.opacity_percent.clamp(20, 100);
        self.grid_spacing = self.grid_spacing.clamp(5, 200);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_get_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"schema_version": 1, "theme": "light"}"#).unwrap();
        let expected = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        assert_eq!(settings, expected);
    }

    #[test]
    fn extreme_values_are_limited() {
        let settings = Settings {
            opacity_percent: 0,
            grid_spacing: 100_000,
            ..Settings::default()
        };
        let limited = settings.within_limits();
        assert_eq!((limited.opacity_percent, limited.grid_spacing), (20, 200));
    }
}
