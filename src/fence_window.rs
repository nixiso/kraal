//! The framed, translucent window around a shell view.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontIndirectW, CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, HTCAPTION, HTCLIENT, HTLEFT, HWND_BOTTOM, IDC_ARROW, LWA_ALPHA, LoadCursorW,
    NONCLIENTMETRICSW, PostMessageW, RegisterClassW, SC_CLOSE, SPI_GETNONCLIENTMETRICS, SPI_SETWORKAREA,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WINDOWPOS, WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENTERSIZEMOVE,
    WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_MOVING, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT,
    WM_SETFOCUS, WM_SETTINGCHANGE, WM_SIZE, WM_SIZING, WM_SYSCOMMAND, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
    WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
    WNDCLASSW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, Result, w};

use crate::display;
use crate::grid_overlay::GridOverlay;
use crate::options::{Dark, List, View};
use crate::shell_view::{self, BACKGROUND, ShellView, WM_OPEN_FOLDER, WM_VIEW_READY};
use crate::snapping::{self, Edges, MinimumSize, Rect, scale};

/// Sent to the app's controller window when the user closes the fence.
pub const WM_FENCE_CLOSED: u32 = WM_APP + 10;
/// Sent to the controller when something else destroyed the fence.
pub const WM_FENCE_LOST: u32 = WM_APP + 11;

const OUTLINE: COLORREF = COLORREF(0x0060_6060);
const TITLE_BACKGROUND: COLORREF = COLORREF(0x002d_2d2d);
const TITLE_TEXT: COLORREF = COLORREF(0x00f0_f0f0);

// Sizes in logical pixels.
const WIDTH: u32 = 520;
const HEIGHT: u32 = 360;
const MARGIN: u32 = 40;
const TITLE_HEIGHT: u32 = 28;
const OUTLINE_WIDTH: u32 = 1;
/// How far from the edge the mouse can grab the fence to resize it.
const GRIP: u32 = 5;
const CORNER_GRIP: u32 = 16;
const MINIMUM_WIDTH: u32 = 120;
const MINIMUM_HEIGHT: u32 = 80;

#[derive(Clone)]
pub struct FenceSettings {
    pub title: String,
    pub folder: PathBuf,
    pub view: View,
    pub dark: Dark,
    pub list: List,
    pub opacity_percent: u8,
    pub controller: HWND,
    /// In logical pixels.
    pub grid_spacing: u32,
    /// Test aid: use this DPI in place of the display's.
    pub pretend_dpi: Option<u32>,
    /// `None` means the default position.
    pub bounds: Option<Rect>,
}

/// What a move or resize started from.
#[derive(Clone, Copy)]
struct Drag {
    cursor: POINT,
    bounds: Rect,
}

pub struct FenceWindow {
    settings: FenceSettings,
    /// Null once the window has been destroyed.
    window: Cell<HWND>,
    /// `Rc` so that a call into the view never holds a borrow: the view sends
    /// messages back to this window while it works.
    view: RefCell<Option<Rc<ShellView>>>,
    closing: Cell<bool>,
    /// The last known position. Kept after the window has been destroyed.
    bounds: Cell<Rect>,
    /// Set while the user is moving or resizing the fence.
    drag: Cell<Option<Drag>>,
    /// Where the mouse button went down on the title bar or a border.
    press: Cell<Option<POINT>>,
    grid: RefCell<Option<GridOverlay>>,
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
    /// Creates and shows a fence. `owner` is the desktop window, if any.
    pub fn create(settings: FenceSettings, owner: Option<HWND>) -> Result<Rc<Self>> {
        let dpi = match settings.pretend_dpi {
            Some(dpi) => dpi,
            None => display::dpi()?,
        };
        let area = display::work_area()?;
        // A remembered position keeps its exact place, even off the grid.
        let bounds = match settings.bounds {
            Some(bounds) => snapping::fit(bounds, area, 1),
            None => snapping::fit(starting_bounds(area, dpi), area, scale(settings.grid_spacing, dpi)),
        };
        let fence = Rc::new(Self {
            settings,
            window: Cell::new(HWND::default()),
            view: RefCell::new(None),
            closing: Cell::new(false),
            bounds: Cell::new(bounds),
            drag: Cell::new(None),
            press: Cell::new(None),
            grid: RefCell::new(None),
        });

        // SAFETY: the pointer given to CreateWindowExW is read in WM_NCCREATE
        // and stored in the window. `Drop` destroys the window before the
        // allocation is freed, and an `Rc` allocation never moves.
        unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("KraalFence"),
                &HSTRING::from(&fence.settings.title),
                WS_POPUP | WS_CLIPCHILDREN,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                owner,
                None,
                Some(GetModuleHandleW(None)?.into()),
                Some(Rc::as_ptr(&fence).cast()),
            )?;
            let window = fence.window.get();
            let alpha = (u32::from(fence.settings.opacity_percent) * 255 / 100) as u8;
            SetLayeredWindowAttributes(window, COLORREF(0), alpha, LWA_ALPHA)?;

            let view = ShellView::create(
                window,
                fence.view_area(),
                &fence.settings.folder,
                fence.settings.view,
                fence.settings.list,
            )?;
            *fence.view.borrow_mut() = Some(Rc::new(view));

            let _ = ShowWindow(window, SW_SHOWNOACTIVATE); // Returns the previous state.
            SetWindowPos(
                window,
                Some(HWND_BOTTOM),
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                SWP_NOACTIVATE,
            )?;
        }
        Ok(fence)
    }

    pub fn window(&self) -> HWND {
        self.window.get()
    }

    pub fn view(&self) -> Option<Rc<ShellView>> {
        self.view.borrow().clone()
    }

    /// Where the fence is, or was when its window was destroyed.
    pub fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn dpi(&self) -> u32 {
        // SAFETY: a stale handle only makes this return 0, handled by `max`.
        let actual = || unsafe { GetDpiForWindow(self.window.get()) }.max(96);
        self.settings.pretend_dpi.unwrap_or_else(actual)
    }

    fn scaled(&self, logical: u32) -> i32 {
        scale(logical, self.dpi())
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

    /// Moves the fence back inside the work area after a display change.
    fn refit(&self, bounds: Rect, spacing: i32) {
        match display::work_area() {
            Ok(area) => {
                let fitted = snapping::fit(bounds, area, spacing);
                if fitted != self.bounds.get() {
                    tracing::info!("the display changed, fence now at {fitted:?}");
                    self.set_bounds(fitted);
                }
            }
            Err(error) => tracing::warn!("could not read the work area: {error}"),
        }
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
        self.drag.set(None);
        // Taken out first, so the borrow has ended when the window is destroyed.
        let grid = self.grid.borrow_mut().take();
        drop(grid);
        tracing::info!("fence now at {:?}", self.bounds.get());
    }

    /// The position to use while dragging. `dragged` is `None` for a move.
    ///
    /// Always worked out from where the drag started. The system's own proposal
    /// builds on the last position, so snapping it would make the fence lag
    /// behind the mouse.
    fn drag_bounds(&self, dragged: Option<Edges>) -> Option<Rect> {
        let drag = self.drag.get()?;
        let area = display::work_area().ok()?;
        let cursor = cursor_position()?;
        // SAFETY: only reads the state of a key.
        let alt_is_down = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
        let grid_spacing = self.scaled(self.settings.grid_spacing);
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
        let bounds = self.bounds.get();
        let (x, y) = (x - bounds.left, y - bounds.top);
        let (border, corner) = (self.scaled(GRIP), self.scaled(CORNER_GRIP));
        let edges = snapping::edges_at(x, y, bounds.width(), bounds.height(), border, corner);
        if edges != Edges::default() {
            // The HT codes are in the same order as the WMSZ codes.
            sizing_code(edges) - WMSZ_LEFT + HTLEFT
        } else if y < self.scaled(TITLE_HEIGHT) {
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
    fn view_area(&self) -> RECT {
        let area = self.client_area();
        let grip = self.scaled(GRIP);
        let top = self.scaled(TITLE_HEIGHT);
        RECT {
            left: grip,
            top,
            right: (area.right - grip).max(grip),
            bottom: (area.bottom - grip).max(top),
        }
    }

    fn paint(&self) {
        let window = self.window.get();
        let area = self.client_area();
        let outline = self.scaled(OUTLINE_WIDTH);
        let inside = RECT {
            left: outline,
            top: outline,
            right: area.right - outline,
            bottom: area.bottom - outline,
        };
        let title = RECT {
            bottom: self.scaled(TITLE_HEIGHT),
            ..inside
        };

        // SAFETY: called only from WM_PAINT, so BeginPaint and EndPaint pair
        // up. Every GDI object made here is deselected and deleted here.
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut paint);
            for (rectangle, colour) in [(area, OUTLINE), (inside, BACKGROUND), (title, TITLE_BACKGROUND)] {
                let brush = CreateSolidBrush(colour);
                FillRect(dc, &rectangle, brush);
                let _ = DeleteObject(brush.into());
            }

            let mut metrics = NONCLIENTMETRICSW {
                cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
                ..Default::default()
            };
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&raw mut metrics).cast()),
                0,
                self.dpi(),
            );
            let font = CreateFontIndirectW(&metrics.lfCaptionFont);
            let old_font = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, TITLE_TEXT);
            let mut text: Vec<u16> = self.settings.title.encode_utf16().collect();
            let mut text_area = RECT {
                left: title.left + self.scaled(10),
                right: title.right - self.scaled(10),
                ..title
            };
            DrawTextW(
                dc,
                &mut text,
                &mut text_area,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            let _ = EndPaint(window, &paint);
        }
    }

    fn tell_controller(&self, message: u32) {
        // SAFETY: posting to a window handle is safe even if it has gone.
        let _ = unsafe { PostMessageW(Some(self.settings.controller), message, WPARAM(0), LPARAM(0)) };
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
                let point = point_from(lparam);
                Some(LRESULT(self.hit_test(point.x, point.y) as isize))
            }
            WM_NCLBUTTONDOWN => {
                self.press.set(Some(point_from(lparam)));
                None // The default handling starts the move or resize.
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
            WM_DISPLAYCHANGE => {
                self.refit(self.bounds.get(), 1);
                None
            }
            WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => {
                self.refit(self.bounds.get(), 1);
                None
            }
            WM_DPICHANGED => {
                // SAFETY: for this message lparam points to the suggested bounds.
                let suggested = unsafe { *(lparam.0 as *const RECT) };
                self.refit(suggested.into(), self.scaled(self.settings.grid_spacing));
                // SAFETY: a stale handle only makes this fail.
                let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if let Some(view) = self.view() {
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
                if let Some(view) = self.view() {
                    view.apply_dark(self.window.get(), self.settings.dark);
                    view.log_state();
                }
                Some(LRESULT(0))
            }
            WM_OPEN_FOLDER => {
                // SAFETY: only BrowserEvents sends this, with a list it gave up.
                unsafe { shell_view::open_in_explorer(lparam.0 as *mut _) };
                Some(LRESULT(0))
            }
            // Alt+F4. Until the tray menu exists, this is how the user exits.
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) == SC_CLOSE as usize => {
                self.tell_controller(WM_FENCE_CLOSED);
                Some(LRESULT(0))
            }
            WM_CLOSE => {
                // Not from Alt+F4, so another program (or the system) sent it.
                tracing::info!("the fence received WM_CLOSE");
                self.tell_controller(WM_FENCE_CLOSED);
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                tracing::info!("the fence window is being destroyed (by us: {})", self.closing.get());
                // Taken out first, so the borrow has ended when the view drops.
                let view = self.view.borrow_mut().take();
                drop(view);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

impl Drop for FenceWindow {
    fn drop(&mut self) {
        self.closing.set(true);
        if !self.window.get().is_invalid() {
            // SAFETY: same thread that created the window. WM_NCDESTROY clears
            // the stored pointer before this returns.
            let _ = unsafe { DestroyWindow(self.window.get()) };
        }
    }
}

unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: WM_NCCREATE carries the pointer given to CreateWindowExW. It
    // stays valid until WM_NCDESTROY clears it (see `create` and `drop`). Only
    // shared references are made from it, and changing fields are in cells.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            let fence = &*(create.lpCreateParams as *const FenceWindow);
            fence.window.set(window);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const FenceWindow;
        if let Some(fence) = pointer.as_ref() {
            if message == WM_NCDESTROY {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                fence.window.set(HWND::default());
                if !fence.closing.get() {
                    fence.tell_controller(WM_FENCE_LOST);
                }
            } else if let Some(result) = fence.handle(message, wparam, lparam) {
                return result;
            }
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

fn cursor_position() -> Option<POINT> {
    let mut cursor = POINT::default();
    // SAFETY: `cursor` is a local.
    unsafe { GetCursorPos(&mut cursor) }.is_ok().then_some(cursor)
}

/// Unpacks a mouse position: two signed 16-bit numbers, because displays to the
/// left of the primary one have negative positions.
fn point_from(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam.0 as i16).into(),
        y: ((lparam.0 >> 16) as i16).into(),
    }
}

/// Top right of the work area.
fn starting_bounds(area: Rect, dpi: u32) -> Rect {
    let right = area.right - scale(MARGIN, dpi);
    let top = area.top + scale(MARGIN, dpi);
    Rect {
        left: right - scale(WIDTH, dpi),
        top,
        right,
        bottom: top + scale(HEIGHT, dpi),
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
