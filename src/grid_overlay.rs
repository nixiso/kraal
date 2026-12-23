//! The faint grid shown while a fence is being moved or resized.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject, HBRUSH, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_OWNER, GWLP_USERDATA, GetWindow, GetWindowLongPtrW, LWA_ALPHA,
    LWA_COLORKEY, RegisterClassW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use crate::snapping::Rect;

const LINE: COLORREF = COLORREF(0x00c0_c0c0);
/// Pixels of this colour are left out, so only the lines show.
const SEE_THROUGH: COLORREF = COLORREF(0);
/// Out of 255.
const LINE_ALPHA: u8 = 64;

/// The grid is visible for as long as this value exists.
pub struct GridOverlay {
    window: HWND,
}

/// Call once before showing any grid.
pub fn register_class() -> Result<()> {
    // SAFETY: the class structure is local and copied by the system, the brush
    // is a stock object, and the window procedure lives as long as the program.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: GetModuleHandleW(None)?.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("KraalGrid"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(())
        }
    }
}

impl GridOverlay {
    /// Covers `area` with grid lines, just below `fence`.
    pub fn show(fence: HWND, area: Rect, spacing: i32) -> Result<Self> {
        // SAFETY: `fence` is a live window of this thread. The spacing is
        // stored as a plain number before the first paint.
        unsafe {
            // Same owner as the fence, so both sit on the desktop together.
            let owner = GetWindow(fence, GW_OWNER).ok();
            let window = CreateWindowExW(
                // TRANSPARENT lets the mouse through to whatever is below.
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("KraalGrid"),
                PCWSTR::null(),
                WS_POPUP,
                area.left,
                area.top,
                area.width(),
                area.height(),
                owner,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let overlay = Self { window }; // From here on, errors destroy it.
            SetWindowLongPtrW(window, GWLP_USERDATA, spacing.max(1) as isize);
            SetLayeredWindowAttributes(window, SEE_THROUGH, LINE_ALPHA, LWA_COLORKEY | LWA_ALPHA)?;
            SetWindowPos(
                window,
                Some(fence),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            Ok(overlay)
        }
    }
}

impl Drop for GridOverlay {
    fn drop(&mut self) {
        // SAFETY: created by this thread. It only fails if already destroyed.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: passes on exactly what the system gave us. BeginPaint and
    // EndPaint pair up, and the brush is deleted after its last use.
    unsafe {
        if message != WM_PAINT {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let spacing = GetWindowLongPtrW(window, GWLP_USERDATA).max(1) as usize;
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let brush = CreateSolidBrush(LINE);
        let dirty: Rect = paint.rcPaint.into();
        for x in (0..dirty.right).step_by(spacing) {
            let line = Rect {
                left: x,
                right: x + 1,
                ..dirty
            };
            FillRect(dc, &line.into(), brush);
        }
        for y in (0..dirty.bottom).step_by(spacing) {
            let line = Rect {
                top: y,
                bottom: y + 1,
                ..dirty
            };
            FillRect(dc, &line.into(), brush);
        }
        let _ = DeleteObject(brush.into());
        let _ = EndPaint(window, &paint);
        LRESULT(0)
    }
}
