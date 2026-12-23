//! Command-line switches used to compare approaches during milestone 1.

use std::path::PathBuf;

pub const USAGE: &str = "usage: kraal [--folder PATH] [--view icons|details] \
[--dark none|colours|theme|both] [--list modern|classic] [--anchor owned|bottom] [--opacity 20..100] [--grid 5..200]";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Icons,
    Details,
}

/// Which documented calls are used to darken the hosted Explorer view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dark {
    None,
    Colours,
    Theme,
    Both,
}

/// Which list control the Explorer view uses inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    /// The one File Explorer uses today. It ignores every documented dark setting.
    Modern,
    /// The older common list control, asked for through `IFolderViewOptions`.
    /// It can be made dark with documented calls, so it is the default.
    Classic,
}

/// How the fence is kept on the desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// The desktop window owns the fence.
    Owned,
    /// No owner; the fence only pins itself to the bottom of the window order.
    Bottom,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// `None` means "create and show the temporary test folder".
    pub folder: Option<PathBuf>,
    pub view: View,
    pub dark: Dark,
    pub list: List,
    pub anchor: Anchor,
    pub opacity_percent: u8,
    /// In logical pixels.
    pub grid_spacing: u32,
    /// Debug builds only: act as if the display had this DPI.
    pub pretend_dpi: Option<u32>,
    /// Debug builds only: use a window of this class in place of the real
    /// desktop, so an Explorer restart can be rehearsed without one.
    pub stand_in_desktop: Option<String>,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut options = Self {
            folder: None,
            view: View::Icons,
            dark: Dark::Both,
            list: List::Classic,
            anchor: Anchor::Owned,
            opacity_percent: 85,
            grid_spacing: 20,
            pretend_dpi: None,
            stand_in_desktop: None,
        };
        while let Some(name) = args.next() {
            let value = args.next().ok_or(USAGE)?;
            match (name.as_str(), value.as_str()) {
                ("--folder", path) => options.folder = Some(PathBuf::from(path)),
                ("--view", "icons") => options.view = View::Icons,
                ("--view", "details") => options.view = View::Details,
                ("--dark", "none") => options.dark = Dark::None,
                ("--dark", "colours") => options.dark = Dark::Colours,
                ("--dark", "theme") => options.dark = Dark::Theme,
                ("--dark", "both") => options.dark = Dark::Both,
                ("--list", "modern") => options.list = List::Modern,
                ("--list", "classic") => options.list = List::Classic,
                ("--anchor", "owned") => options.anchor = Anchor::Owned,
                ("--anchor", "bottom") => options.anchor = Anchor::Bottom,
                ("--opacity", percent) => {
                    options.opacity_percent = percent.parse().ok().filter(|p| (20..=100).contains(p)).ok_or(USAGE)?;
                }
                ("--grid", spacing) => {
                    options.grid_spacing = spacing.parse().ok().filter(|s| (5..=200).contains(s)).ok_or(USAGE)?;
                }
                ("--pretend-dpi", dpi) if cfg!(debug_assertions) => {
                    options.pretend_dpi = Some(dpi.parse().ok().filter(|d| (96..=480).contains(d)).ok_or(USAGE)?);
                }
                ("--stand-in-desktop", class) if cfg!(debug_assertions) => {
                    options.stand_in_desktop = Some(class.to_owned())
                }
                _ => return Err(USAGE.to_owned()),
            }
        }
        Ok(options)
    }
}
