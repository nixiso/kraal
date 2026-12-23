//! Fence colours, free of Win32 calls.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Black,
    Light,
}

pub const ALL: [(&str, Theme); 3] = [
    ("Dark grey", Theme::Dark),
    ("Black", Theme::Black),
    ("Light", Theme::Light),
];

/// Colours are written as Windows wants them: `0x00BBGGRR`.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub outline: u32,
    pub title_background: u32,
    pub title_text: u32,
    pub background: u32,
    pub text: u32,
    pub subtext: u32,
}

impl Theme {
    pub fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette {
                is_dark: true,
                outline: 0x0060_6060,
                title_background: 0x002d_2d2d,
                title_text: 0x00f0_f0f0,
                background: 0x001c_1c1c,
                text: 0x00f0_f0f0,
                subtext: 0x00a0_a0a0,
            },
            Self::Black => Palette {
                is_dark: true,
                outline: 0x0040_4040,
                title_background: 0x0010_1010,
                title_text: 0x00f0_f0f0,
                background: 0x0000_0000,
                text: 0x00f0_f0f0,
                subtext: 0x00a0_a0a0,
            },
            Self::Light => Palette {
                is_dark: false,
                outline: 0x00b0_b0b0,
                title_background: 0x00e6_e6e6,
                title_text: 0x0020_2020,
                background: 0x00fa_fafa,
                text: 0x0020_2020,
                subtext: 0x0060_6060,
            },
        }
    }
}
