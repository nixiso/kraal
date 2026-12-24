//! Popup menus, and the one shown when a fence's title bar is right-clicked.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MENU_ITEM_FLAGS, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    PostMessageW, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR, Result};

use crate::layout_storage::{DATE_MODIFIED, Fence, NAME, SIZE, TYPE, ViewMode};

#[derive(Clone, Copy, Debug)]
pub enum Command {
    View(ViewMode, i32),
    SortBy(&'static str),
    SortAscending(bool),
    Rename,
    ToggleLock,
    OpenFolder,
    NewFence,
    LinkFolder,
    AddAllFolders,
    Remove,
    Exit,
}

const VIEWS: [(&str, ViewMode, i32); 7] = [
    ("Extra large icons", ViewMode::Icons, 256),
    ("Large icons", ViewMode::Icons, 96),
    ("Medium icons", ViewMode::Icons, 48),
    ("Small icons", ViewMode::SmallIcons, 16),
    ("List", ViewMode::List, 16),
    ("Details", ViewMode::Details, 16),
    ("Tiles", ViewMode::Tiles, 48),
];

/// Destroys the menu, and any submenu attached to it, when dropped.
pub struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: this value owns the menu.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// Remembers which command each item stands for. Item numbers are positions in
/// `commands`, plus one: 0 means "nothing chosen".
pub struct Builder<C> {
    commands: Vec<C>,
}

impl<C: Clone> Builder<C> {
    pub fn new() -> Self {
        Self { commands: Vec::new() }
    }

    pub fn item(&mut self, menu: &Menu, text: &str, checked: bool, command: C) -> Result<()> {
        self.commands.push(command);
        let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
        append(menu, flags, self.commands.len(), text)
    }

    /// Shows the menu and waits for a choice.
    pub fn choose(&self, menu: &Menu, window: HWND, at: POINT) -> Option<C> {
        // SAFETY: the menu and window are alive. The menu only closes on an
        // outside click if its window is in front, and the WM_NULL afterwards
        // is the documented way to make the next menu behave.
        let chosen = unsafe {
            let _ = SetForegroundWindow(window);
            let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
            let chosen = TrackPopupMenu(menu.0, flags, at.x, at.y, None, window, None);
            let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
            chosen.0 as usize
        };
        chosen
            .checked_sub(1)
            .and_then(|index| self.commands.get(index).cloned())
    }
}

pub fn new_menu() -> Result<Menu> {
    // SAFETY: no arguments, and the result is owned by `Menu`.
    unsafe { CreatePopupMenu() }.map(Menu)
}

/// For names chosen by the user: a single & would underline the next letter.
pub fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

fn append(menu: &Menu, flags: MENU_ITEM_FLAGS, id: usize, text: &str) -> Result<()> {
    // SAFETY: the menu is alive and the text is copied by the call.
    unsafe { AppendMenuW(menu.0, flags, id, &HSTRING::from(text)) }
}

pub fn separator(menu: &Menu) -> Result<()> {
    // SAFETY: the menu is alive, and separators have no text.
    unsafe { AppendMenuW(menu.0, MF_SEPARATOR, 0, PCWSTR::null()) }
}

pub fn submenu(menu: &Menu, text: &str, child: Menu) -> Result<()> {
    append(menu, MF_POPUP, child.0.0 as usize, text)?;
    std::mem::forget(child); // The parent menu owns it now.
    Ok(())
}

/// Shows a fence's menu and waits for a choice.
pub fn show(window: HWND, at: POINT, fence: &Fence) -> Result<Option<Command>> {
    let mut builder = Builder::new();
    let menu = new_menu()?;

    let view = new_menu()?;
    for (text, mode, size) in VIEWS {
        let current = fence.view.mode == mode && (mode != ViewMode::Icons || fence.view.icon_size == size);
        builder.item(&view, text, current, Command::View(mode, size))?;
    }
    submenu(&menu, "View", view)?;

    let sort = new_menu()?;
    let first = fence.view.sort.first();
    for (text, property) in [
        ("Name", NAME),
        ("Date modified", DATE_MODIFIED),
        ("Type", TYPE),
        ("Size", SIZE),
    ] {
        let current = first.is_some_and(|sort| sort.property == property);
        builder.item(&sort, text, current, Command::SortBy(property))?;
    }
    separator(&sort)?;
    let ascending = first.is_none_or(|sort| sort.ascending);
    builder.item(&sort, "Ascending", ascending, Command::SortAscending(true))?;
    builder.item(&sort, "Descending", !ascending, Command::SortAscending(false))?;
    submenu(&menu, "Sort by", sort)?;

    separator(&menu)?;
    builder.item(&menu, "Rename title", false, Command::Rename)?;
    builder.item(&menu, "Lock position", fence.locked, Command::ToggleLock)?;
    builder.item(&menu, "Open folder", false, Command::OpenFolder)?;
    separator(&menu)?;
    builder.item(&menu, "New kraal...", false, Command::NewFence)?;
    builder.item(&menu, "New kraal from existing folder...", false, Command::LinkFolder)?;
    builder.item(&menu, "Add kraals for all folders...", false, Command::AddAllFolders)?;
    builder.item(&menu, "Remove kraal...", false, Command::Remove)?;
    separator(&menu)?;
    builder.item(&menu, "Exit Kraal", false, Command::Exit)?;

    Ok(builder.choose(&menu, window, at))
}
