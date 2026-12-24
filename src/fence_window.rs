//! The framed, translucent window around a shell view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontIndirectW, CreateSolidBrush, DC_BRUSH, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawTextW, EndPaint, FW_BOLD, FW_NORMAL, FillRect, GetStockObject, HDC,
    HFONT, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GWLP_USERDATA, GetClientRect,
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HTBORDER, HTCAPTION, HTCLIENT, HTLEFT,
    HWND_BOTTOM, IDC_ARROW, LWA_ALPHA, LoadCursorW, NONCLIENTMETRICSW, PostMessageW, RegisterClassW, SC_CLOSE,
    SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WINDOWPOS, WM_ACTIVATE,
    WM_APP, WM_CLOSE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_MOVING, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCRBUTTONUP, WM_PAINT,
    WM_SETFOCUS, WM_SIZE, WM_SIZING, WM_SYSCOMMAND, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WMSZ_BOTTOM,
    WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WNDCLASSW,
    WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, Result, w};

use crate::display::Display;
use crate::grid_overlay::GridOverlay;
use crate::layout_storage::{Fence, Place, Sort, ViewMode, ViewSettings};
use crate::menu::{self, Command};
use crate::rename_box::{RenameBox, WM_RENAME_DONE};
use crate::shell_view::{self, ShellView, WM_OPEN_FOLDER, WM_VIEW_READY};
use crate::snapping::{self, Edges, MinimumSize, Rect, scale};
use crate::theme::Theme;

// Messages to the app's controller window. `wparam` is the fence's window.
/// Something else destroyed the fence.
pub const WM_FENCE_LOST: u32 = WM_APP + 10;
/// The user asked to remove this fence.
pub const WM_REMOVE_FENCE: u32 = WM_APP + 11;
/// The user asked for another fence, in a new folder.
pub const WM_NEW_FENCE: u32 = WM_APP + 12;
/// The user asked for another fence, showing an existing folder.
pub const WM_LINK_FOLDER: u32 = WM_APP + 13;
/// The user asked for a fence for every folder in the default folder.
pub const WM_ADD_ALL_FOLDERS: u32 = WM_APP + 16;
/// The user asked to exit.
pub const WM_EXIT: u32 = WM_APP + 14;
/// The display may have changed.
pub const WM_CHECK_DISPLAY: u32 = WM_APP + 15;

/// Posted to the fence by its folder check. `wparam` is 1 if the folder exists.
const WM_FOLDER_CHECKED: u32 = WM_APP + 4;

// Sizes in logical pixels.
pub const WIDTH: u32 = 520;
pub const HEIGHT: u32 = 360;
/// How far from the edge the mouse can grab the fence to resize it.
const GRIP: u32 = 5;
const CORNER_GRIP: u32 = 16;
const MINIMUM_WIDTH: u32 = 120;
const MINIMUM_HEIGHT: u32 = 80;

/// The same for every fence.
#[derive(Clone)]
pub struct Common {
    pub opacity_percent: u8,
    /// In logical pixels.
    pub grid_spacing: u32,
    pub theme: Rc<Theme>,
    pub hidden: bool,
    pub controller: HWND,
}

#[derive(Clone, Copy, PartialEq)]
enum FolderState {
    /// Not known yet. Lasts for a moment after the fence appears.
    Checking,
    Available,
    Unavailable,
}

/// What a move or resize started from.
#[derive(Clone, Copy)]
struct Drag {
    cursor: POINT,
    bounds: Rect,
}

pub struct FenceWindow {
    common: RefCell<Common>,
    /// What gets saved. Kept up to date as the user changes things.
    record: RefCell<Fence>,
    display: Cell<Display>,
    /// Null once the window has been destroyed.
    window: Cell<HWND>,
    /// `Rc` so that a call into the view never holds a borrow: the view sends
    /// messages back to this window while it works.
    view: RefCell<Option<Rc<ShellView>>>,
    /// True once the saved view settings have been applied to `view`.
    view_is_ready: Cell<bool>,
    folder_state: Cell<FolderState>,
    check_is_running: Cell<bool>,
    closing: Cell<bool>,
    bounds: Cell<Rect>,
    /// Set while the user is moving or resizing the fence.
    drag: Cell<Option<Drag>>,
    /// Where the mouse button went down on the title bar or a border.
    press: Cell<Option<POINT>>,
    grid: RefCell<Option<GridOverlay>>,
    rename_box: RefCell<Option<RenameBox>>,
}

/// Call once before creating any fence.
pub fn register_class() -> Result<()> {
    // SAFETY: the class structure is local and copied by the system. The window
    // procedure has the required signature and lives as long as the program.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("KraalFence"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(())
        }
    }
}

impl FenceWindow {
    /// Creates and shows a fence. `owner` is the desktop window. Call
    /// [`close`](Self::close) before dropping the result.
    pub fn create(record: Fence, common: Common, display: Display, owner: HWND) -> Result<Rc<Self>> {
        let fence = Rc::new(Self {
            common: RefCell::new(common),
            record: RefCell::new(record),
            display: Cell::new(display),
            window: Cell::new(HWND::default()),
            view: RefCell::new(None),
            view_is_ready: Cell::new(false),
            folder_state: Cell::new(FolderState::Checking),
            check_is_running: Cell::new(false),
            closing: Cell::new(false),
            bounds: Cell::default(),
            drag: Cell::new(None),
            press: Cell::new(None),
            grid: RefCell::new(None),
            rename_box: RefCell::new(None),
        });
        fence.bounds.set(fence.wanted_bounds());
        if let Err(error) = fence.create_window(owner) {
            fence.close();
            return Err(error);
        }
        fence.check_folder();
        Ok(fence)
    }

    fn create_window(self: &Rc<Self>, owner: HWND) -> Result<()> {
        let bounds = self.bounds.get();
        let title = HSTRING::from(&self.record.borrow().title);
        // SAFETY: the pointer given to CreateWindowExW is read in WM_NCCREATE
        // and stored in the window. `close` or `Drop` destroys the window
        // before the allocation is freed, and an `Rc` allocation never moves.
        unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("KraalFence"),
                &title,
                WS_POPUP | WS_CLIPCHILDREN,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                Some(owner),
                None,
                Some(GetModuleHandleW(None)?.into()),
                Some(Rc::as_ptr(self).cast()),
            )?;
            let window = self.window.get();
            self.apply_opacity()?;
            self.apply_visibility();
            SetWindowPos(
                window,
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        }
    }

    fn apply_opacity(&self) -> Result<()> {
        let alpha = (u32::from(self.common().opacity_percent) * 255 / 100) as u8;
        // SAFETY: a stale handle only makes this fail.
        unsafe { SetLayeredWindowAttributes(self.window.get(), COLORREF(0), alpha, LWA_ALPHA) }
    }

    fn apply_visibility(&self) {
        let how = if self.common().hidden {
            SW_HIDE
        } else {
            SW_SHOWNOACTIVATE
        };
        // SAFETY: a stale handle only makes this fail. It returns the old state.
        let _ = unsafe { ShowWindow(self.window.get(), how) };
    }

    /// Takes over changed settings at once.
    pub fn settings_changed(&self, common: Common) {
        let old = self.common.replace(common.clone());
        if common.hidden != old.hidden {
            self.apply_visibility();
        }
        if common.opacity_percent != old.opacity_percent
            && let Err(error) = self.apply_opacity()
        {
            tracing::warn!("could not change the opacity: {error}");
        }
        if common.theme != old.theme {
            if self.is_rolled_up() {
                self.set_bounds(self.wanted_bounds());
            }
            if let Some(view) = self.view() {
                view.set_area(self.view_area()); // The title bar may have a new height.
            }
            self.apply_colours();
            self.repaint();
        }
    }

    pub fn set_locked(&self, locked: bool) {
        self.record.borrow_mut().locked = locked;
    }

    /// A copy, so that no borrow is held while other code runs.
    fn common(&self) -> Common {
        self.common.borrow().clone()
    }

    fn theme(&self) -> Rc<Theme> {
        self.common.borrow().theme.clone()
    }

    fn apply_colours(&self) {
        if let Some(view) = self.view().filter(|_| self.view_is_ready.get())
            && let Err(error) = view.apply_colours(self.window.get(), &self.theme())
        {
            tracing::warn!("could not change the colours: {error}");
        }
    }

    /// Destroys the window. The record stays readable.
    pub fn close(&self) {
        self.closing.set(true);
        if !self.window.get().is_invalid() {
            // SAFETY: same thread that created the window. WM_NCDESTROY clears
            // the stored pointer before this returns.
            let _ = unsafe { DestroyWindow(self.window.get()) };
        }
    }

    pub fn record(&self) -> Fence {
        self.record.borrow().clone()
    }

    pub fn is_renaming_in(&self, window: HWND) -> bool {
        self.rename_box.borrow().as_ref().is_some_and(|b| b.window() == window)
    }

    /// Picks up view changes the user made inside the Explorer view.
    pub fn update_record(&self) {
        let Some(view) = self.view().filter(|_| self.view_is_ready.get()) else {
            return;
        };
        let mut now = match view.read(self.display.get().dpi) {
            Ok(now) => now,
            Err(error) => {
                tracing::debug!("could not read the view: {error}");
                return;
            }
        };
        let saved = self.record.borrow().view.clone();
        if now.mode != ViewMode::Details {
            now.columns = saved.columns;
        } else if saved.mode != ViewMode::Details {
            // The user has just switched to details. Give the new column header
            // its colours and the widths from last time.
            now.columns = saved.columns;
            self.record.borrow_mut().view = now;
            self.apply_view();
            return;
        }
        self.record.borrow_mut().view = now;
    }

    fn apply_view(&self) {
        let Some(view) = self.view() else { return };
        let settings = self.record.borrow().view.clone();
        let result = view
            .apply(&settings, self.display.get().dpi)
            .and_then(|()| view.apply_colours(self.window.get(), &self.theme()));
        if let Err(error) = result {
            tracing::warn!("could not apply the view settings: {error}");
        }
    }

    /// Asks a background thread whether the folder exists. A disconnected
    /// network drive can take many seconds to answer.
    pub fn check_folder(&self) {
        if self.check_is_running.replace(true) {
            return;
        }
        let folder = self.record.borrow().folder.clone();
        let window = self.window.get().0 as isize; // Handles cannot cross threads, numbers can.
        std::thread::spawn(move || {
            let exists = usize::from(folder.is_dir());
            // SAFETY: posting to a window handle is safe even if it has gone.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(window as *mut _)),
                    WM_FOLDER_CHECKED,
                    WPARAM(exists),
                    LPARAM(0),
                )
            };
        });
    }

    fn folder_checked(&self, exists: bool) {
        self.check_is_running.set(false);
        if exists == self.view().is_some() && self.folder_state.get() != FolderState::Checking {
            return;
        }
        let folder = self.record.borrow().folder.clone();
        self.view_is_ready.set(false);
        // Taken out first, so the borrow has ended when the view drops.
        let old = self.view.borrow_mut().take();
        drop(old);

        let mut state = FolderState::Unavailable;
        if exists {
            match ShellView::create(self.window.get(), self.view_area(), &folder) {
                Ok(view) => {
                    *self.view.borrow_mut() = Some(Rc::new(view));
                    state = FolderState::Available;
                }
                Err(error) => tracing::warn!("could not show {}: {error}", folder.display()),
            }
        } else if self.folder_state.get() != FolderState::Unavailable {
            tracing::warn!("{} is not available", folder.display());
        }
        self.folder_state.set(state);
        self.repaint();
    }

    fn repaint(&self) {
        // SAFETY: a stale handle only makes this fail.
        let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
    }

    pub fn window(&self) -> HWND {
        self.window.get()
    }

    pub fn view(&self) -> Option<Rc<ShellView>> {
        self.view.borrow().clone()
    }

    pub fn is_rolled_up(&self) -> bool {
        self.record.borrow().rolled_up
    }

    /// The room the fence needs when it is not rolled up.
    pub fn full_bounds(&self) -> Rect {
        let display = self.display.get();
        let place = place_for(&self.record.borrow(), &display);
        place.bounds(display.area, display.dpi, self.common().grid_spacing)
    }

    /// Where the fence belongs, going by its record.
    fn wanted_bounds(&self) -> Rect {
        if !self.is_rolled_up() {
            return self.full_bounds();
        }
        let display = self.display.get();
        let height = self.scaled(self.theme().title_bar_height());
        place_for(&self.record.borrow(), &display).rolled_up_bounds(display.area, display.dpi, height)
    }

    /// Shows only the title bar, or the whole fence again.
    fn toggle_rolled_up(&self) {
        let rolled_up = !self.is_rolled_up();
        self.record.borrow_mut().rolled_up = rolled_up;
        // Taken from the view first, or keys such as Delete would still act on
        // files that can no longer be seen.
        // SAFETY: same thread that created the window.
        let _ = unsafe { SetFocus(Some(self.window.get())) };
        self.set_bounds(self.wanted_bounds());
        self.raise_above_other_fences();
        if !rolled_up && let Some(view) = self.view() {
            view.focus();
        }
        self.repaint();
    }

    /// An open fence may cover others that are rolled up. Moves those to the
    /// bottom instead of raising this one, so that no fence can end up in front
    /// of a normal window.
    fn raise_above_other_fences(&self) {
        // SAFETY: only looks up windows and changes their order. Nothing is
        // borrowed while the other fences handle the messages this sends.
        unsafe {
            let mut others = Vec::new();
            let mut last = None;
            // Finds them from top to bottom.
            while let Ok(window) = FindWindowExW(None, last, w!("KraalFence"), None) {
                // Another copy of Kraal may have fences too.
                let is_ours = GetWindowThreadProcessId(window, None) == GetCurrentThreadId();
                if is_ours && window == self.window.get() && others.is_empty() {
                    return; // Already in front of the others.
                }
                if is_ours && window != self.window.get() {
                    others.push(window);
                }
                last = Some(window);
            }
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
            for window in others {
                let _ = SetWindowPos(window, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
            }
        }
    }

    fn scaled(&self, logical: u32) -> i32 {
        scale(logical, self.display.get().dpi)
    }

    fn set_bounds(&self, bounds: Rect) {
        // SAFETY: a stale handle only makes this fail.
        let result = unsafe {
            SetWindowPos(
                self.window.get(),
                None,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if let Err(error) = result {
            tracing::warn!("could not move the fence: {error}");
        }
    }

    /// Puts the fence where it belongs on a changed display. The saved place is
    /// left alone, so changing back restores it exactly.
    pub fn display_changed(&self, display: Display) {
        self.display.set(display);
        self.set_bounds(self.wanted_bounds());
        if let Some(view) = self.view() {
            view.set_area(self.view_area());
        }
        if self.view_is_ready.get() {
            self.apply_view(); // Column widths depend on the scaling.
        }
        self.repaint();
        tracing::info!("the display changed, fence now at {:?}", self.bounds.get());
    }

    fn start_drag(&self) {
        // By now the mouse may have moved away from where it was pressed, so
        // starting from its current position would leave the fence trailing.
        let cursor = self.press.take().or_else(cursor_position);
        self.drag.set(cursor.map(|cursor| Drag {
            cursor,
            bounds: self.bounds.get(),
        }));
    }

    fn end_drag(&self) {
        let started_at = self.drag.take().map(|drag| drag.bounds);
        // Taken out first, so the borrow has ended when the window is destroyed.
        let grid = self.grid.borrow_mut().take();
        drop(grid);
        let mut bounds = self.bounds.get();
        if started_at == Some(bounds) {
            return; // Only a click.
        }
        if self.is_rolled_up() {
            bounds.bottom = bounds.top + self.full_bounds().height();
        }
        let display = self.display.get();
        let place = Place::new(bounds, display.area, display.dpi);
        self.record.borrow_mut().places.insert(display.key(), place);
    }

    /// The position to use while dragging. `dragged` is `None` for a move.
    ///
    /// Always worked out from where the drag started. The system's own proposal
    /// builds on the last position, so snapping it would make the fence lag
    /// behind the mouse.
    fn drag_bounds(&self, dragged: Option<Edges>) -> Option<Rect> {
        let drag = self.drag.get()?;
        let area = self.display.get().area;
        let cursor = cursor_position()?;
        // SAFETY: only reads the state of a key.
        let alt_is_down = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
        let grid_spacing = self.scaled(self.common().grid_spacing);
        self.show_grid(area, grid_spacing);

        let spacing = if alt_is_down { 1 } else { grid_spacing };
        let (x, y) = (cursor.x - drag.cursor.x, cursor.y - drag.cursor.y);
        Some(match dragged {
            None => snapping::snap_move(snapping::moved_by(drag.bounds, x, y), area, spacing),
            Some(edges) => {
                let minimum = MinimumSize {
                    width: self.scaled(MINIMUM_WIDTH),
                    height: self.scaled(MINIMUM_HEIGHT),
                };
                let wanted = snapping::resized_by(drag.bounds, edges, x, y);
                snapping::snap_resize(wanted, edges, area, spacing, minimum)
            }
        })
    }

    /// Shown on the first real movement, so a plain click does not flash it.
    fn show_grid(&self, area: Rect, spacing: i32) {
        if self.grid.borrow().is_some() {
            return;
        }
        match GridOverlay::show(self.window.get(), area, spacing) {
            Ok(grid) => *self.grid.borrow_mut() = Some(grid),
            Err(error) => tracing::warn!("could not show the grid: {error}"),
        }
    }

    /// Tells the system which part of the fence is at a screen position.
    fn hit_test(&self, x: i32, y: i32) -> u32 {
        if self.is_rolled_up() {
            return HTCAPTION; // Only the title bar is there, and it has a fixed size.
        }
        let bounds = self.bounds.get();
        let (x, y) = (x - bounds.left, y - bounds.top);
        let (border, corner) = (self.scaled(GRIP), self.scaled(CORNER_GRIP));
        let edges = snapping::edges_at(x, y, bounds.width(), bounds.height(), border, corner);
        if self.record.borrow().locked && edges != Edges::default() {
            HTBORDER // A border that cannot be dragged.
        } else if edges != Edges::default() {
            // The HT codes are in the same order as the WMSZ codes.
            sizing_code(edges) - WMSZ_LEFT + HTLEFT
        } else if y < self.scaled(self.theme().title_bar_height()) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    }

    fn client_area(&self) -> RECT {
        let mut area = RECT::default();
        // SAFETY: `area` is a local. On failure it stays empty.
        let _ = unsafe { GetClientRect(self.window.get(), &mut area) };
        area
    }

    /// The part of the window below the title bar and inside the resize grips.
    /// Rolling up leaves it alone: the view is then cut off by the window's edge,
    /// and keeps its scroll position.
    fn view_area(&self) -> RECT {
        let mut area = self.client_area();
        if self.is_rolled_up() {
            area.bottom = self.full_bounds().height();
        }
        let grip = self.scaled(GRIP);
        let top = self.scaled(self.theme().title_bar_height());
        RECT {
            left: grip,
            top,
            right: (area.right - grip).max(grip),
            bottom: (area.bottom - grip).max(top),
        }
    }

    fn paint(&self) {
        let window = self.window.get();
        let theme = self.theme();
        let area = self.client_area();
        let outline = self.scaled(self.theme().outline_width);
        let inside = RECT {
            left: outline,
            top: outline,
            right: area.right - outline,
            bottom: area.bottom - outline,
        };
        let title = RECT {
            // Leaves room for the outline when the fence is rolled up.
            bottom: self.scaled(self.theme().title_bar_height()).min(inside.bottom),
            ..inside
        };

        // SAFETY: called only from WM_PAINT, so BeginPaint and EndPaint pair
        // up. Every GDI object made here is deselected and deleted here.
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut paint);
            for (rectangle, colour) in [
                (area, theme.outline.for_windows()),
                (inside, theme.background.for_windows()),
                (title, theme.title_background.for_windows()),
            ] {
                let brush = CreateSolidBrush(COLORREF(colour));
                FillRect(dc, &rectangle, brush);
                let _ = DeleteObject(brush.into());
            }

            let font = self.title_font();
            let message_font = CreateFontIndirectW(&self.system_fonts().lfMessageFont);
            let old_font = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(theme.title_text.for_windows()));
            let mut text: Vec<u16> = self.record.borrow().title.encode_utf16().collect();
            let style = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
            DrawTextW(dc, &mut text, &mut self.title_text_area(), style);
            if self.folder_state.get() == FolderState::Unavailable {
                let folder = self.record.borrow().folder.display().to_string();
                let message =
                    format!("This folder is not available:\n{folder}\n\nIt will appear here when it is back.");
                SetTextColor(dc, COLORREF(theme.text.for_windows()));
                SelectObject(dc, message_font.into());
                let mut text: Vec<u16> = message.encode_utf16().collect();
                let mut area = self.view_area();
                area.left += self.scaled(12);
                area.top += self.scaled(12);
                area.right -= self.scaled(12);
                DrawTextW(dc, &mut text, &mut area, DT_WORDBREAK | DT_NOPREFIX);
            }
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(message_font.into());
            let _ = EndPaint(window, &paint);
        }
    }

    fn title_text_area(&self) -> RECT {
        let inset = self.scaled(10);
        RECT {
            left: inset,
            top: self.scaled(self.theme().outline_width),
            right: (self.client_area().right - inset).max(inset),
            bottom: self.scaled(self.theme().title_bar_height()),
        }
    }

    /// The caller must delete the font.
    fn title_font(&self) -> HFONT {
        let theme = self.theme();
        let mut font = self.system_fonts().lfCaptionFont;
        if let Some(name) = &theme.title_font {
            // Windows picks a similar font if this one is not installed. The
            // name must end with a 0, so the last place is never filled.
            font.lfFaceName = [0; 32];
            for (to, from) in font.lfFaceName[..31].iter_mut().zip(name.encode_utf16()) {
                *to = from;
            }
        }
        if let Some(points) = theme.title_size {
            // Negative means the size of the letters, without the line spacing.
            // There are 72 points to the inch.
            font.lfHeight = -((points * self.display.get().dpi + 36) / 72).cast_signed();
        }
        let weight = if theme.title_bold { FW_BOLD } else { FW_NORMAL };
        font.lfWeight = weight.0 as i32;
        // SAFETY: `font` is a local, and its name ends with a 0.
        unsafe { CreateFontIndirectW(&font) }
    }

    /// The fonts Windows itself uses, at this display's scaling.
    fn system_fonts(&self) -> NONCLIENTMETRICSW {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: the call writes one NONCLIENTMETRICSW, and `metrics` is one.
        // On failure it stays empty, which gives a default font.
        let _ = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&raw mut metrics).cast()),
                0,
                self.display.get().dpi,
            )
        };
        metrics
    }

    fn start_rename(&self) {
        let mut area = self.title_text_area();
        // Text boxes draw their text at the top, so start where the title does.
        let theme = self.theme();
        area.top = self.scaled((theme.title_bar_height() - theme.title_line_height()) / 2);
        area.bottom -= self.scaled(3);
        let title = self.record.borrow().title.clone();
        match RenameBox::open(self.window.get(), area, &title, self.title_font()) {
            Ok(rename_box) => *self.rename_box.borrow_mut() = Some(rename_box),
            Err(error) => tracing::warn!("could not rename: {error}"),
        }
    }

    /// Does nothing if the rename has already ended: closing the box takes its
    /// focus away, which reports the end a second time.
    fn end_rename(&self, keep: bool) {
        let Some(rename_box) = self.rename_box.borrow_mut().take() else {
            return;
        };
        let title = rename_box.text().trim().to_owned();
        drop(rename_box);
        if keep && !title.is_empty() {
            // SAFETY: the window is alive during its own message.
            let _ = unsafe { SetWindowTextW(self.window.get(), &HSTRING::from(&title)) };
            self.record.borrow_mut().title = title;
        }
        self.repaint();
    }

    fn show_menu(&self, at: POINT) {
        self.update_record(); // So the ticks match what is on screen.
        let record = self.record();
        let command = match menu::show(self.window.get(), at, &record) {
            Ok(Some(command)) => command,
            Ok(None) => return,
            Err(error) => return tracing::warn!("could not show the menu: {error}"),
        };
        tracing::info!("menu command: {command:?}");
        let mut view = record.view;
        match command {
            Command::View(mode, icon_size) => {
                view.mode = mode;
                view.icon_size = icon_size;
                self.change_view(view);
            }
            Command::SortBy(property) => {
                let ascending = view.sort.first().is_none_or(|sort| sort.ascending);
                view.sort = vec![Sort {
                    property: property.to_owned(),
                    ascending,
                }];
                self.change_view(view);
            }
            Command::SortAscending(ascending) => {
                if let Some(sort) = view.sort.first_mut() {
                    sort.ascending = ascending;
                }
                self.change_view(view);
            }
            Command::Rename => self.start_rename(),
            Command::ToggleLock => self.record.borrow_mut().locked = !record.locked,
            Command::OpenFolder => shell_view::open_folder(&record.folder),
            Command::NewFence => self.tell_controller(WM_NEW_FENCE),
            Command::LinkFolder => self.tell_controller(WM_LINK_FOLDER),
            Command::AddAllFolders => self.tell_controller(WM_ADD_ALL_FOLDERS),
            Command::Remove => self.tell_controller(WM_REMOVE_FENCE),
            Command::Exit => self.tell_controller(WM_EXIT),
        }
    }

    fn change_view(&self, view: ViewSettings) {
        self.record.borrow_mut().view = view;
        if self.view_is_ready.get() {
            self.apply_view();
        }
    }

    fn tell_controller(&self, message: u32) {
        let window = WPARAM(self.window.get().0 as usize);
        // SAFETY: posting to a window handle is safe even if it has gone.
        let _ = unsafe { PostMessageW(Some(self.common().controller), message, window, LPARAM(0)) };
    }

    /// Returns `None` for messages that need the default handling.
    fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_WINDOWPOSCHANGING => {
                // Clicking a window normally raises it. Keep the fence at the
                // bottom, behind every application window.
                // SAFETY: for this message lparam is a WINDOWPOS we may edit.
                let position = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
                if !position.flags.contains(SWP_NOZORDER) {
                    position.hwndInsertAfter = HWND_BOTTOM;
                }
                None
            }
            WM_WINDOWPOSCHANGED => {
                let mut bounds = RECT::default();
                // SAFETY: `bounds` is a local.
                if unsafe { GetWindowRect(self.window.get(), &mut bounds) }.is_ok() {
                    self.bounds.set(bounds.into());
                }
                None // The default handling sends WM_SIZE.
            }
            WM_SIZE => {
                if let Some(view) = self.view() {
                    view.set_area(self.view_area());
                }
                // The outline and title depend on the size.
                // SAFETY: a stale handle only makes this fail.
                let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                let point = point_from(lparam.0);
                Some(LRESULT(self.hit_test(point.x, point.y) as isize))
            }
            WM_NCLBUTTONDOWN => {
                if self.record.borrow().locked {
                    return Some(LRESULT(0));
                }
                self.press.set(Some(point_from(lparam.0)));
                None // The default handling starts the move or resize.
            }
            WM_NCLBUTTONDBLCLK => {
                if wparam.0 as u32 == HTCAPTION {
                    self.toggle_rolled_up();
                }
                Some(LRESULT(0))
            }
            WM_ACTIVATE => {
                if wparam.0 & 0xFFFF != 0 {
                    self.raise_above_other_fences();
                }
                None // The default handling sets the keyboard focus.
            }
            WM_NCRBUTTONUP => {
                self.show_menu(point_from(lparam.0));
                Some(LRESULT(0))
            }
            WM_RENAME_DONE => {
                self.end_rename(wparam.0 == 1);
                Some(LRESULT(0))
            }
            WM_CTLCOLOREDIT => {
                // The rename box asks for its colours.
                let dc = HDC(wparam.0 as *mut _);
                let theme = self.theme();
                // SAFETY: the device context is valid for this message, and
                // the stock brush never needs deleting.
                let brush = unsafe {
                    SetTextColor(dc, COLORREF(theme.title_text.for_windows()));
                    SetBkColor(dc, COLORREF(theme.title_background.for_windows()));
                    SetDCBrushColor(dc, COLORREF(theme.title_background.for_windows()));
                    GetStockObject(DC_BRUSH)
                };
                Some(LRESULT(brush.0 as isize))
            }
            WM_FOLDER_CHECKED => {
                self.folder_checked(wparam.0 == 1);
                Some(LRESULT(0))
            }
            WM_ENTERSIZEMOVE => {
                self.start_drag();
                Some(LRESULT(0))
            }
            WM_EXITSIZEMOVE => {
                self.end_drag();
                Some(LRESULT(0))
            }
            WM_MOVING | WM_SIZING => {
                let dragged = (message == WM_SIZING).then(|| edges_from_code(wparam.0 as u32));
                let bounds = self.drag_bounds(dragged)?;
                // SAFETY: for these messages lparam is a RECT we may edit.
                unsafe { *(lparam.0 as *mut RECT) = bounds.into() };
                Some(LRESULT(1))
            }
            // The app works out the new position for every fence, so the
            // suggested one is not used.
            WM_DPICHANGED => {
                self.tell_controller(WM_CHECK_DISPLAY);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if let Some(view) = self.view().filter(|_| !self.is_rolled_up()) {
                    view.focus();
                }
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)), // WM_PAINT covers everything.
            WM_PAINT => {
                self.paint();
                Some(LRESULT(0))
            }
            WM_VIEW_READY => {
                self.apply_view();
                self.view_is_ready.set(true);
                Some(LRESULT(0))
            }
            WM_OPEN_FOLDER => {
                // SAFETY: only BrowserEvents sends this, with a list it gave up.
                unsafe { shell_view::open_id_list(lparam.0 as *mut _) };
                Some(LRESULT(0))
            }
            // Alt+F4 on a fence would close every fence, which nobody expects
            // from the desktop. The tray menu has Exit.
            WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_CLOSE as usize => Some(LRESULT(0)),
            // Another program asking Kraal to close.
            WM_CLOSE => {
                self.tell_controller(WM_EXIT);
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                // Taken out first, so the borrow has ended when the view drops.
                let view = self.view.borrow_mut().take();
                drop(view);
                let rename_box = self.rename_box.borrow_mut().take();
                drop(rename_box);
                let grid = self.grid.borrow_mut().take();
                drop(grid);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

impl Drop for FenceWindow {
    fn drop(&mut self) {
        let window = self.window.get();
        if !window.is_invalid() {
            // Only reached if `close` was forgotten. Clearing the pointer first
            // means that no message can reach this value while it is going away.
            // SAFETY: same thread that created the window.
            unsafe {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                let _ = DestroyWindow(window);
            }
        }
    }
}

unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: WM_NCCREATE carries the pointer given to CreateWindowExW, which
    // came from an `Rc`. It stays valid until WM_NCDESTROY or `Drop` clears it.
    // Taking a share of the `Rc` for each message keeps the fence alive even if
    // the app lets go of it while a menu or dialog is open. Only shared
    // references are made, and changing fields are in cells.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            let fence = &*(create.lpCreateParams as *const FenceWindow);
            fence.window.set(window);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const FenceWindow;
        if !pointer.is_null() {
            Rc::increment_strong_count(pointer);
            let fence = Rc::from_raw(pointer);
            if message == WM_NCDESTROY {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                if !fence.closing.get() {
                    fence.tell_controller(WM_FENCE_LOST);
                }
                fence.window.set(HWND::default());
            } else if let Some(result) = fence.handle(message, wparam, lparam) {
                return result;
            }
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// The saved place for this resolution, or else for any other one.
fn place_for(record: &Fence, display: &Display) -> Place {
    let place = record
        .places
        .get(&display.key())
        .or_else(|| record.places.values().next());
    place.copied().unwrap_or(Place {
        left: 0,
        top: 0,
        width: WIDTH as i32,
        height: HEIGHT as i32,
        dpi: 96,
    })
}

fn cursor_position() -> Option<POINT> {
    let mut cursor = POINT::default();
    // SAFETY: `cursor` is a local.
    unsafe { GetCursorPos(&mut cursor) }.is_ok().then_some(cursor)
}

/// Unpacks a mouse position: two signed 16-bit numbers, because displays to the
/// left of the primary one have negative positions.
pub fn point_from(packed: isize) -> POINT {
    POINT {
        x: (packed as i16).into(),
        y: ((packed >> 16) as i16).into(),
    }
}

/// The `WMSZ_` code for each set of edges the user can drag.
const SIZING_CODES: [(u32, Edges); 8] = [
    (WMSZ_LEFT, edges(true, false, false, false)),
    (WMSZ_RIGHT, edges(false, false, true, false)),
    (WMSZ_TOP, edges(false, true, false, false)),
    (WMSZ_TOPLEFT, edges(true, true, false, false)),
    (WMSZ_TOPRIGHT, edges(false, true, true, false)),
    (WMSZ_BOTTOM, edges(false, false, false, true)),
    (WMSZ_BOTTOMLEFT, edges(true, false, false, true)),
    (WMSZ_BOTTOMRIGHT, edges(false, false, true, true)),
];

const fn edges(left: bool, top: bool, right: bool, bottom: bool) -> Edges {
    Edges {
        left,
        top,
        right,
        bottom,
    }
}

fn edges_from_code(code: u32) -> Edges {
    let found = SIZING_CODES.iter().find(|(known, _)| *known == code);
    found.map(|(_, edges)| *edges).unwrap_or_default()
}

fn sizing_code(edges: Edges) -> u32 {
    let found = SIZING_CODES.iter().find(|(_, known)| *known == edges);
    found.map_or(WMSZ_BOTTOMRIGHT, |(code, _)| *code)
}
