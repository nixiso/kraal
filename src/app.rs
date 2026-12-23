//! Starts the program, runs the message loop, and brings the fence back when
//! Explorer restarts.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetShellWindow, KillTimer, MSG,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetTimer, TranslateMessage, WINDOW_EX_STYLE, WM_KEYFIRST,
    WM_KEYLAST, WM_TIMER, WNDCLASSW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::fence_window::{self, FenceSettings, FenceWindow, WM_FENCE_CLOSED, WM_FENCE_LOST};
use crate::options::{Anchor, Options};
use crate::snapping::Rect;
use crate::{grid_overlay, shell_view, test_folder};

const RESTORE_TIMER: usize = 1;
const RESTORE_INTERVAL_MS: u32 = 500;

/// Everything runs on one thread, so the state lives in a thread-local.
struct App {
    options: Options,
    folder: PathBuf,
    controller: HWND,
    taskbar_created: u32,
    fence: RefCell<Option<Rc<FenceWindow>>>,
    /// Where the fence was, so it returns there after Explorer restarts.
    last_bounds: Cell<Option<Rect>>,
}

thread_local! {
    static APP: Cell<Option<&'static App>> = const { Cell::new(None) };
}

pub fn run(options: Options) -> Result<()> {
    // SAFETY: called once at the start of the UI thread, and paired with
    // OleUninitialize after every COM object has been dropped. This also makes
    // the thread a single-threaded apartment.
    unsafe { OleInitialize(None)? };
    let result = run_with_ole(options);
    // SAFETY: pairs with the successful OleInitialize above.
    unsafe { OleUninitialize() };
    result
}

fn run_with_ole(options: Options) -> Result<()> {
    let folder = match &options.folder {
        Some(folder) => folder.clone(),
        None => test_folder::create()?,
    };
    tracing::info!("showing {} with {options:?}", folder.display());

    fence_window::register_class()?;
    grid_overlay::register_class()?;
    // SAFETY: the string is static.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let controller = create_controller()?;
    // Leaked on purpose: window procedures use it until the process ends.
    let app: &'static App = Box::leak(Box::new(App {
        options,
        folder,
        controller,
        taskbar_created,
        fence: RefCell::new(None),
        last_bounds: Cell::new(None),
    }));
    APP.set(Some(app));

    app.create_fence()?;
    app.run_message_loop();
    app.drop_fence();
    Ok(())
}

impl App {
    fn create_fence(&self) -> Result<()> {
        let owner = match self.options.anchor {
            Anchor::Bottom => None,
            Anchor::Owned => Some(self.desktop_window().ok_or_else(|| {
                windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "there is no desktop window yet")
            })?),
        };
        let title = self
            .folder
            .file_name()
            .unwrap_or(self.folder.as_os_str())
            .to_string_lossy()
            .into_owned();
        let settings = FenceSettings {
            title,
            folder: self.folder.clone(),
            view: self.options.view,
            dark: self.options.dark,
            list: self.options.list,
            opacity_percent: self.options.opacity_percent,
            grid_spacing: self.options.grid_spacing,
            pretend_dpi: self.options.pretend_dpi,
            bounds: self.last_bounds.get(),
            controller: self.controller,
        };
        let fence = FenceWindow::create(settings, owner)?;
        tracing::info!("fence {:?} created, owner {owner:?}", fence.window());
        self.replace_fence(Some(fence));
        Ok(())
    }

    fn drop_fence(&self) {
        self.replace_fence(None);
    }

    fn replace_fence(&self, fence: Option<Rc<FenceWindow>>) {
        // The old fence drops after the borrow ends, because destroying a
        // window sends messages that may look at this field.
        let old = self.fence.replace(fence);
        drop(old);
    }

    /// The window that shows the desktop, created by Explorer.
    fn desktop_window(&self) -> Option<HWND> {
        // SAFETY: both calls only look up a handle.
        let window = unsafe {
            match &self.options.stand_in_desktop {
                Some(class) => FindWindowW(&HSTRING::from(class), PCWSTR::null()).unwrap_or_default(),
                None => GetShellWindow(),
            }
        };
        (!window.is_invalid()).then_some(window)
    }

    fn schedule_restore(&self) {
        // SAFETY: the controller window belongs to this thread.
        unsafe { SetTimer(Some(self.controller), RESTORE_TIMER, RESTORE_INTERVAL_MS, None) };
    }

    /// Recreates the fence. Keeps retrying, because Explorer announces its
    /// taskbar and creates its desktop window in no promised order.
    fn try_restore(&self) {
        if let Some(fence) = self.fence.borrow().as_ref() {
            self.last_bounds.set(Some(fence.bounds()));
        }
        self.drop_fence();
        match self.create_fence() {
            Ok(()) => {
                // SAFETY: the controller window belongs to this thread.
                let _ = unsafe { KillTimer(Some(self.controller), RESTORE_TIMER) };
                tracing::info!("fence restored");
            }
            Err(error) => tracing::info!("waiting for the desktop: {error}"),
        }
    }

    fn run_message_loop(&self) {
        let mut message = MSG::default();
        // SAFETY: `message` is a local. GetMessageW returns 0 for WM_QUIT and
        // -1 on error, and both end the loop.
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if !self.view_used(&message) {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }

    /// Lets the Explorer view handle its own shortcut keys.
    fn view_used(&self, message: &MSG) -> bool {
        if !(WM_KEYFIRST..=WM_KEYLAST).contains(&message.message) {
            return false;
        }
        let fence = self.fence.borrow().clone();
        fence.is_some_and(|fence| {
            shell_view::is_inside(fence.window(), message.hwnd)
                && fence.view().is_some_and(|view| view.translate(message))
        })
    }
}

/// A hidden top-level window that outlives the fence. It must be top level:
/// message-only windows do not receive the `TaskbarCreated` broadcast.
fn create_controller() -> Result<HWND> {
    // SAFETY: the class structure is local and copied by the system, and the
    // window procedure lives as long as the program.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(controller_procedure),
            hInstance: instance,
            lpszClassName: w!("KraalController"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("KraalController"),
            w!("Kraal"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

unsafe extern "system" fn controller_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(app) = APP.get() {
        match message {
            WM_FENCE_CLOSED => {
                // SAFETY: only ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            WM_FENCE_LOST => {
                tracing::warn!("the fence was destroyed from outside");
                app.schedule_restore();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == RESTORE_TIMER => {
                app.try_restore();
                return LRESULT(0);
            }
            _ if message == app.taskbar_created => {
                tracing::info!("Explorer restarted (TaskbarCreated)");
                app.schedule_restore();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    // SAFETY: passes on exactly what the system gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
