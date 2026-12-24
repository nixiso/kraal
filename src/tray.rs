//! The tray icon and its menu.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO, WM_APP};
use windows::core::Result;

use crate::menu::{Builder, literal, new_menu, separator, submenu};
use crate::settings::Settings;
use crate::theme::{self, ThemeChoice};

/// Sent to the controller window when the icon is clicked. The low half of
/// `lparam` says how, and `wparam` holds the position.
pub const WM_TRAY: u32 = WM_APP + 20;

const ICON_ID: u32 = 1;
const OPACITIES: [u8; 7] = [100, 95, 90, 85, 75, 65, 50];
const SPACINGS: [u32; 5] = [10, 20, 40, 60, 80];

#[derive(Clone, Debug)]
pub enum TrayCommand {
    NewFence,
    LinkFolder,
    AddAllFolders,
    LockAll(bool),
    HideAll(bool),
    ChooseDefaultFolder,
    Theme(ThemeChoice),
    NewTheme,
    /// Open the file of the theme with this name.
    EditTheme(String),
    OpenThemesFolder,
    Opacity(u8),
    GridSpacing(u32),
    StartWithWindows(bool),
    Exit,
}

/// What the menu needs to know to show the right ticks.
pub struct MenuState<'a> {
    pub settings: &'a Settings,
    /// The names of the user's own themes.
    pub themes: &'a [String],
    pub has_fences: bool,
    pub all_locked: bool,
    pub hidden: bool,
    pub starts_with_windows: bool,
}

/// The icon is in the tray for as long as this value exists.
pub struct TrayIcon {
    window: HWND,
    icon: HICON,
}

impl TrayIcon {
    /// `size` is in physical pixels.
    pub fn new(window: HWND, size: i32) -> Result<Self> {
        let tray_icon = Self {
            window,
            icon: draw_icon(size)?,
        };
        tray_icon.show();
        Ok(tray_icon)
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    /// Needed again after Explorer restarts, because it forgets every icon.
    pub fn show(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icon;
        for (to, from) in data.szTip.iter_mut().zip("Kraal".encode_utf16()) {
            *to = from;
        }
        data.Anonymous = NOTIFYICONDATAW_0 {
            uVersion: NOTIFYICON_VERSION_4,
        };
        // SAFETY: `data` is filled in and outlives both calls.
        let added = unsafe {
            Shell_NotifyIconW(NIM_ADD, &data).as_bool() && Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        };
        if !added {
            // Normal while Windows is starting. TaskbarCreated brings it back.
            tracing::info!("the tray is not ready");
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        // SAFETY: this value owns the icon, which the tray no longer needs.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// Draws a small fence: an outline, a title bar and four files.
fn draw_icon(size: i32) -> Result<HICON> {
    const CLEAR: u32 = 0;
    const LINE: u32 = 0xffe8_e8e8;
    const BODY: u32 = 0xff30_3030;
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            // The drawing is designed on a grid of 16 by 16.
            let (column, row) = (x * 16 / size, y * 16 / size);
            let outside = !(1..15).contains(&column) || !(2..14).contains(&row);
            let on_outline = column == 1 || column == 14 || row == 13;
            let in_title = row <= 4;
            let in_file = matches!(column, 4 | 5 | 6 | 9 | 10 | 11) && matches!(row, 6 | 7 | 9 | 10);
            pixels.push(match () {
                () if outside => CLEAR,
                () if on_outline || in_title || in_file => LINE,
                () => BODY,
            });
        }
    }
    // One bit per pixel, in rows of whole 16-bit words. The colours carry their
    // own transparency, so the mask stays empty.
    let mask = vec![0u16; ((size + 15) / 16 * size) as usize];
    // SAFETY: both buffers have the size their bitmap needs. Windows copies the
    // bitmaps into the icon, so they are deleted here.
    unsafe {
        let colour = CreateBitmap(size, size, 1, 32, Some(pixels.as_ptr().cast()));
        let mask = CreateBitmap(size, size, 1, 1, Some(mask.as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: colour,
            ..Default::default()
        });
        let _ = DeleteObject(colour.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

/// Shows the menu and waits for a choice.
pub fn show_menu(window: HWND, at: POINT, state: &MenuState) -> Result<Option<TrayCommand>> {
    let mut builder = Builder::new();
    let settings = state.settings;

    let menu = new_menu()?;
    builder.item(&menu, "New fence...", false, TrayCommand::NewFence)?;
    let text = "New fence from existing folder...";
    builder.item(&menu, text, false, TrayCommand::LinkFolder)?;
    let text = "Add fences for all folders...";
    builder.item(&menu, text, false, TrayCommand::AddAllFolders)?;
    if state.has_fences {
        separator(&menu)?;
        let lock = TrayCommand::LockAll(!state.all_locked);
        builder.item(&menu, "Lock all fences", state.all_locked, lock)?;
        let text = if state.hidden {
            "Show all fences"
        } else {
            "Hide all fences"
        };
        builder.item(&menu, text, false, TrayCommand::HideAll(!state.hidden))?;
    }
    separator(&menu)?;

    let options = new_menu()?;
    let folder = literal(&settings.default_folder.display().to_string());
    let text = format!("Default folder: {folder}...");
    builder.item(&options, &text, false, TrayCommand::ChooseDefaultFolder)?;

    let themes = new_menu()?;
    for (text, theme) in theme::BUILT_IN {
        builder.item(&themes, text, theme == settings.theme, TrayCommand::Theme(theme))?;
    }
    if !state.themes.is_empty() {
        separator(&themes)?;
    }
    for name in state.themes {
        let theme = ThemeChoice::File(name.clone());
        let current = theme == settings.theme;
        builder.item(&themes, &literal(name), current, TrayCommand::Theme(theme))?;
    }
    separator(&themes)?;
    builder.item(&themes, "New theme from this one...", false, TrayCommand::NewTheme)?;
    if let ThemeChoice::File(name) = &settings.theme {
        let text = format!("Edit {}...", literal(name));
        builder.item(&themes, &text, false, TrayCommand::EditTheme(name.clone()))?;
    }
    builder.item(&themes, "Open themes folder", false, TrayCommand::OpenThemesFolder)?;
    submenu(&options, "Theme", themes)?;

    let opacities = new_menu()?;
    let mut choices = with_current(&OPACITIES, settings.opacity_percent);
    choices.reverse(); // Most solid first.
    for percent in choices {
        let current = percent == settings.opacity_percent;
        builder.item(
            &opacities,
            &format!("{percent}%"),
            current,
            TrayCommand::Opacity(percent),
        )?;
    }
    submenu(&options, "Opacity", opacities)?;

    let spacings = new_menu()?;
    for spacing in with_current(&SPACINGS, settings.grid_spacing) {
        let current = spacing == settings.grid_spacing;
        let command = TrayCommand::GridSpacing(spacing);
        builder.item(&spacings, &format!("{spacing} pixels"), current, command)?;
    }
    submenu(&options, "Grid spacing", spacings)?;

    let start = TrayCommand::StartWithWindows(!state.starts_with_windows);
    builder.item(&options, "Start with Windows", state.starts_with_windows, start)?;
    submenu(&menu, "Settings", options)?;

    separator(&menu)?;
    builder.item(&menu, "Exit Kraal", false, TrayCommand::Exit)?;
    Ok(builder.choose(&menu, window, at))
}

/// The usual choices in rising order, plus the current one if the user typed
/// something else into the settings file.
fn with_current<T: Copy + Ord>(usual: &[T], current: T) -> Vec<T> {
    let mut choices = usual.to_vec();
    choices.push(current);
    choices.sort();
    choices.dedup();
    choices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unusual_value_is_offered_too() {
        assert_eq!(with_current(&[40, 10, 20], 20), [10, 20, 40]);
        assert_eq!(with_current(&[10, 20, 40], 33), [10, 20, 33, 40]);
    }
}
