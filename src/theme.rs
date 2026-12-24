//! What a theme holds, and the themes that come with Kraal, free of Win32 calls.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::json_file::Versioned;

/// The theme that the settings file names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Black,
    Light,
    /// One of the user's own themes: the file's name without `.json`.
    File(String),
}

pub const BUILT_IN: [(&str, ThemeChoice); 3] = [
    ("Dark grey", ThemeChoice::Dark),
    ("Black", ThemeChoice::Black),
    ("Light", ThemeChoice::Light),
];

/// Written as `#rrggbb` in theme files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    red: u8,
    green: u8,
    blue: u8,
}

impl Colour {
    const fn grey(level: u8) -> Self {
        Self {
            red: level,
            green: level,
            blue: level,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        // Checked first, because the conversion below would accept a plus sign.
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some(Self { red, green, blue })
    }

    /// The number Windows wants: `0x00BBGGRR`.
    pub fn for_windows(self) -> u32 {
        u32::from_be_bytes([0, self.blue, self.green, self.red])
    }

    /// How bright the colour looks. The eye is most sensitive to green.
    fn is_dark(self) -> bool {
        let [red, green, blue] = [self.red, self.green, self.blue].map(u32::from);
        (red * 299 + green * 587 + blue * 114) / 1000 < 128
    }
}

impl Serialize for Colour {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue))
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text)
            .ok_or_else(|| de::Error::custom(format!("\"{text}\" is not a colour, write it like \"#1c1c1c\"")))
    }
}

/// Fields missing from a theme file get their values from Dark grey. Unknown
/// ones are refused, so that a spelling mistake is noticed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub schema_version: u32,
    pub background: Colour,
    pub text: Colour,
    /// Less important text, such as the second line in the tiles view.
    pub secondary_text: Colour,
    pub outline: Colour,
    /// In logical pixels.
    pub outline_width: u32,
    pub title_background: Colour,
    pub title_text: Colour,
    /// `None` means the font Windows uses for title bars.
    pub title_font: Option<String>,
    /// In points. `None` means the size Windows uses for title bars.
    pub title_size: Option<u32>,
    pub title_bold: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            schema_version: Self::VERSION,
            background: Colour::grey(0x1c),
            text: Colour::grey(0xf0),
            secondary_text: Colour::grey(0xa0),
            outline: Colour::grey(0x60),
            outline_width: 1,
            title_background: Colour::grey(0x2d),
            title_text: Colour::grey(0xf0),
            title_font: None,
            title_size: None,
            title_bold: true,
        }
    }
}

impl Versioned for Theme {
    const VERSION: u32 = 1;
}

impl Theme {
    pub fn black() -> Self {
        Self {
            background: Colour::grey(0x00),
            outline: Colour::grey(0x40),
            title_background: Colour::grey(0x10),
            ..Self::default()
        }
    }

    pub fn light() -> Self {
        Self {
            background: Colour::grey(0xfa),
            text: Colour::grey(0x20),
            secondary_text: Colour::grey(0x60),
            outline: Colour::grey(0xb0),
            title_background: Colour::grey(0xe6),
            title_text: Colour::grey(0x20),
            ..Self::default()
        }
    }

    /// Scroll bars and selections only come in dark and light, so the
    /// background decides which ones fit.
    pub fn is_dark(&self) -> bool {
        self.background.is_dark()
    }

    /// Brings numbers typed by hand into a usable range.
    pub fn within_limits(mut self) -> Self {
        self.outline_width = self.outline_width.min(5); // The view starts 5 pixels in.
        self.title_size = self.title_size.map(|size| size.clamp(6, 24));
        self
    }

    /// A starting point for a new theme, with every value filled in so that
    /// it is clear what can be changed.
    pub fn as_template(&self) -> Self {
        let mut theme = self.clone();
        theme.title_font.get_or_insert_with(|| "Segoe UI".to_owned());
        theme.title_size.get_or_insert(9);
        theme
    }

    /// The height of one line of title text, in logical pixels. A point is 4/3
    /// of a pixel, and a line is about 4/3 of the font size.
    pub fn title_line_height(&self) -> u32 {
        self.title_size.unwrap_or(9) * 16 / 9
    }

    /// In logical pixels.
    pub fn title_bar_height(&self) -> u32 {
        (self.title_line_height() + 10).max(28)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_written_and_converted() {
        let colour: Colour = serde_json::from_str(r##""#12aBff""##).unwrap();
        assert_eq!(colour.for_windows(), 0x00ff_ab12);
        assert_eq!(serde_json::to_string(&colour).unwrap(), r##""#12abff""##);
        for bad in ["12abff", "#12abf", "#12abfg", "#+2abff", "red", ""] {
            assert_eq!(Colour::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn missing_fields_come_from_dark_grey() {
        let theme: Theme = serde_json::from_str(r##"{"schema_version": 1, "background": "#001122"}"##).unwrap();
        let expected = Theme {
            background: Colour::parse("#001122").unwrap(),
            ..Theme::default()
        };
        assert_eq!(theme, expected);
    }

    #[test]
    fn a_misspelled_field_is_refused() {
        assert!(serde_json::from_str::<Theme>(r##"{"backgruond": "#001122"}"##).is_err());
    }

    #[test]
    fn the_background_decides_between_dark_and_light() {
        assert!(Theme::default().is_dark());
        assert!(Theme::black().is_dark());
        assert!(!Theme::light().is_dark());
    }

    #[test]
    fn extreme_sizes_are_limited_and_the_title_bar_fits_the_text() {
        let theme = Theme {
            outline_width: 99,
            title_size: Some(500),
            ..Theme::default()
        }
        .within_limits();
        assert_eq!((theme.outline_width, theme.title_size), (5, Some(24)));
        assert!(theme.title_bar_height() > theme.title_line_height());
        assert_eq!(Theme::default().title_bar_height(), 28);
        assert_eq!(Theme::default().as_template().title_bar_height(), 28);
    }
}
