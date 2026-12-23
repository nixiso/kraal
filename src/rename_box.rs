//! The text box that covers the title bar while a fence is being renamed.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL, GetParent, GetWindowTextLengthW, GetWindowTextW, PostMessageW,
    SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_NCDESTROY, WM_SETFONT,
    WS_CHILD, WS_VISIBLE,
};
use windows::core::{HSTRING, Result, w};

/// Posted to the fence when editing ends. `wparam` is 1 to keep the new title.
pub const WM_RENAME_DONE: u32 = WM_APP + 3;

pub struct RenameBox {
    window: HWND,
    font: HFONT,
}

impl RenameBox {
    /// Takes over `font`.
    pub fn open(fence: HWND, area: RECT, title: &str, font: HFONT) -> Result<Self> {
        // SAFETY: `fence` is a live window of this thread, the text is copied,
        // and the subclass procedure lives as long as the program.
        unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &HSTRING::from(title),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                Some(fence),
                None,
                None,
                None,
            )?;
            let rename_box = Self { window, font };
            let _ = SetWindowSubclass(window, Some(procedure), 1, 0);
            SendMessageW(window, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            SendMessageW(window, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); // Select all.
            let _ = SetFocus(Some(window));
            Ok(rename_box)
        }
    }

    pub fn window(&self) -> HWND {
        self.window
    }

    pub fn text(&self) -> String {
        // SAFETY: the window belongs to this value, and the buffer is local.
        unsafe {
            let mut buffer = vec![0u16; GetWindowTextLengthW(self.window) as usize + 1];
            let length = GetWindowTextW(self.window, &mut buffer) as usize;
            String::from_utf16_lossy(&buffer[..length])
        }
    }
}

impl Drop for RenameBox {
    fn drop(&mut self) {
        // SAFETY: this value owns both. The font goes last, after its last use.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteObject(self.font.into());
        }
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let finish = |keep: usize| {
        // Posted, because the box must not be destroyed inside its own handler.
        // SAFETY: `window` is alive during its own message.
        unsafe {
            if let Ok(fence) = GetParent(window) {
                let _ = PostMessageW(Some(fence), WM_RENAME_DONE, WPARAM(keep), LPARAM(0));
            }
        }
        LRESULT(0)
    };
    let key = wparam.0 as u16;
    match message {
        WM_KEYDOWN if key == VK_RETURN.0 => return finish(1),
        WM_KEYDOWN if key == VK_ESCAPE.0 => return finish(0),
        // These would only make the box beep.
        WM_CHAR if key == VK_RETURN.0 || key == VK_ESCAPE.0 => return LRESULT(0),
        WM_KILLFOCUS => {
            finish(1);
        }
        // SAFETY: removes the procedure that was added in `open`.
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(window, Some(procedure), id);
        },
        _ => {}
    }
    // SAFETY: passes on exactly what the system gave us.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
