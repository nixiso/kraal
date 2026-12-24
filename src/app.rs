//! Starts the program, runs the message loop, saves the layout, and brings the
//! fences back when Explorer restarts.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::SystemTime;

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DONT_VERIFY, NIN_SELECT, NINF_KEY, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetShellWindow, KillTimer, MSG,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetTimer, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE,
    WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_KEYFIRST, WM_KEYLAST, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW,
    WS_POPUP,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

use crate::display::Display;
use crate::fence_window::{
    self, Common, FenceWindow, WM_ADD_ALL_FOLDERS, WM_CHECK_DISPLAY, WM_EXIT, WM_FENCE_LOST, WM_LINK_FOLDER,
    WM_NEW_FENCE, WM_REMOVE_FENCE, point_from,
};
use crate::json_file::{self, Versioned};
use crate::layout_storage::{Fence, LayoutFile, Place, ViewSettings};
use crate::options::Options;
use crate::settings::Settings;
use crate::snapping::{self, MinimumSize, Rect};
use crate::theme::{Theme, ThemeChoice};
use crate::tray::{self, MenuState, TrayCommand, TrayIcon, WM_TRAY};
use crate::{autostart, folders, grid_overlay, prompt, shell_view, theme_files};

const RESTORE_TIMER: usize = 1;
const RESTORE_INTERVAL_MS: u32 = 500;
/// Notices changes that nothing announces: a new view mode, a wider column, a
/// folder that has gone, or new display scaling.
const WATCH_TIMER: usize = 2;
const WATCH_INTERVAL_MS: u32 = 1000;
/// Folders are checked once in this many watch intervals.
const FOLDER_CHECK_EVERY: u32 = 5;

/// New fences may be made this small, in logical pixels, so that they all fit.
const SMALLEST_NEW_WIDTH: u32 = 200;
const SMALLEST_NEW_HEIGHT: u32 = 120;

/// Everything runs on one thread, so the state lives in a thread-local.
struct App {
    options: Options,
    layout_path: PathBuf,
    settings_path: PathBuf,
    settings: RefCell<Settings>,
    themes_folder: PathBuf,
    /// The theme in use.
    theme: RefCell<Rc<Theme>>,
    /// When its file was last changed, as of the last load and the last look.
    /// `None` for a theme that comes with Kraal, or a missing file.
    theme_loaded: Cell<Option<SystemTime>>,
    theme_seen: Cell<Option<SystemTime>>,
    /// Fences can be hidden for a while. Not saved: they are back next time.
    hidden: Cell<bool>,
    controller: HWND,
    tray_icon: RefCell<Option<TrayIcon>>,
    taskbar_created: u32,
    display: Cell<Display>,
    fences: RefCell<Vec<Rc<FenceWindow>>>,
    /// Fences without a window, while Explorer is restarting.
    waiting: RefCell<Vec<Fence>>,
    /// What the layout file holds now.
    saved: RefCell<LayoutFile>,
    save_has_failed: Cell<bool>,
    question_is_open: Cell<bool>,
    ticks: Cell<u32>,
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
    fs::create_dir_all(&options.data_folder)?;
    // Two copies would overwrite each other's layout. Windows releases the lock
    // when the program ends, even after a crash.
    let lock = File::create(options.data_folder.join("running.lock"))?;
    if lock.try_lock().is_err() {
        tracing::warn!("Kraal is already running");
        return Ok(());
    }

    let layout_path = options.data_folder.join("layout.json");
    let settings_path = options.data_folder.join("settings.json");
    let is_first_run = !layout_path.exists();
    let Some(layout) = load_or_explain::<LayoutFile>(&layout_path) else {
        return Ok(());
    };
    let Some(mut settings) = load_or_explain::<Settings>(&settings_path) else {
        return Ok(());
    };
    if settings.default_folder.as_os_str().is_empty() {
        settings.default_folder = documents_folder()?.join("Kraal");
    }
    tracing::info!("{} fences in {}", layout.fences.len(), layout_path.display());

    fence_window::register_class()?;
    grid_overlay::register_class()?;
    // SAFETY: the string is static.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let controller = create_controller()?;
    // Leaked on purpose: window procedures use it until the process ends.
    let app: &'static App = Box::leak(Box::new(App {
        display: Cell::new(Display::current(options.pretend_dpi)?),
        themes_folder: options.data_folder.join("themes"),
        theme: RefCell::default(),
        theme_loaded: Cell::new(None),
        theme_seen: Cell::new(None),
        options,
        layout_path,
        settings_path,
        settings: RefCell::new(settings.within_limits()),
        hidden: Cell::new(false),
        controller,
        tray_icon: RefCell::new(None),
        taskbar_created,
        fences: RefCell::new(Vec::new()),
        waiting: RefCell::new(layout.fences.clone()),
        saved: RefCell::new(layout),
        save_has_failed: Cell::new(false),
        question_is_open: Cell::new(false),
        ticks: Cell::new(0),
    }));
    APP.set(Some(app));

    let icon_size = snapping::scale(16, app.display.get().dpi);
    *app.tray_icon.borrow_mut() = Some(TrayIcon::new(controller, icon_size)?);

    let theme_result = app.load_theme();
    if let Err(error) = app.show_waiting() {
        // Normal when Windows starts Kraal before the desktop exists.
        tracing::info!("waiting for the desktop: {error}");
        app.schedule_restore();
    }
    // SAFETY: the controller window belongs to this thread.
    unsafe { SetTimer(Some(controller), WATCH_TIMER, WATCH_INTERVAL_MS, None) };
    if let Err(problem) = theme_result {
        app.ask(|| prompt::warn(&problem)); // Last, so that the fences are already there.
    }
    if is_first_run {
        app.new_fence();
    }

    app.run_message_loop();
    app.save();
    app.close_all();
    let tray_icon = app.tray_icon.take();
    drop(tray_icon);
    Ok(())
}

/// The user's Documents folder, which may have been moved to another drive.
fn documents_folder() -> Result<PathBuf> {
    // SAFETY: the returned string is copied before it is freed with the
    // matching function.
    unsafe {
        // Without checking that it exists: creating a folder there does that.
        let path = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DONT_VERIFY, None)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(text?.into())
    }
}

/// Going on after a failure would mean starting again from nothing, so the
/// caller stops instead.
fn load_or_explain<T: Versioned>(path: &Path) -> Option<T> {
    match json_file::load(path) {
        Ok(value) => Some(value),
        Err(error) => {
            prompt::warn(&format!(
                "Kraal could not read one of its files, so it has not started. The file has not been changed.\n\n{}\n\n{error}",
                path.display()
            ));
            None
        }
    }
}

impl App {
    /// A copy of the list, so that no borrow is held while fences do things
    /// that send messages back here.
    fn fences(&self) -> Vec<Rc<FenceWindow>> {
        self.fences.borrow().clone()
    }

    fn common(&self) -> Common {
        let settings = self.settings.borrow();
        Common {
            opacity_percent: settings.opacity_percent,
            grid_spacing: settings.grid_spacing,
            theme: self.theme.borrow().clone(),
            hidden: self.hidden.get(),
            controller: self.controller,
        }
    }

    /// Changes the settings, applies them to every fence, and saves them.
    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.borrow_mut());
        self.update_fences();
        let settings = self.settings.borrow().clone();
        if let Err(error) = json_file::save(&self.settings_path, &settings) {
            prompt::warn(&format!("Could not save the settings.\n\n{error}"));
        }
    }

    fn update_fences(&self) {
        for fence in self.fences() {
            fence.settings_changed(self.common());
        }
    }

    /// Loads the theme that the settings name. On failure the current one stays,
    /// and the error is for the user.
    fn load_theme(&self) -> std::result::Result<(), String> {
        let choice = self.settings.borrow().theme.clone();
        let mut modified = None;
        let result = match &choice {
            ThemeChoice::Dark => Ok(Theme::default()),
            ThemeChoice::Black => Ok(Theme::black()),
            ThemeChoice::Light => Ok(Theme::light()),
            ThemeChoice::File(name) => {
                // Read before the file, so that a change in between is noticed.
                modified = theme_files::modified(&self.themes_folder, name);
                theme_files::load(&self.themes_folder, name).map_err(|error| {
                    let path = theme_files::path_of(&self.themes_folder, name);
                    format!(
                        "Kraal could not use the theme \"{name}\".\n\n{}\n\n{error}",
                        path.display()
                    )
                })
            }
        };
        // Also after a failure, so that each mistake is reported only once.
        self.theme_loaded.set(modified);
        self.theme_seen.set(modified);
        *self.theme.borrow_mut() = Rc::new(result?);
        Ok(())
    }

    /// Changes to another theme, unless it cannot be used.
    fn choose_theme(&self, choice: ThemeChoice) {
        let old = std::mem::replace(&mut self.settings.borrow_mut().theme, choice.clone());
        match self.load_theme() {
            Ok(()) => self.change_settings(|settings| settings.theme = choice),
            Err(problem) => {
                self.settings.borrow_mut().theme = old;
                // Watch the old theme's file again. What is wrong with it, if
                // anything, has been reported before.
                let _ = self.load_theme();
                self.update_fences();
                self.ask(|| prompt::warn(&problem));
            }
        }
    }

    /// Applies a theme file that the user has just saved.
    fn check_theme(&self) {
        let ThemeChoice::File(name) = self.settings.borrow().theme.clone() else {
            return;
        };
        let modified = theme_files::modified(&self.themes_folder, &name);
        // Wait until the file stays the same for one interval, because some
        // editors write it in steps. A missing file keeps the current theme.
        let is_settled = self.theme_seen.replace(modified) == modified;
        if modified.is_none() || !is_settled || modified == self.theme_loaded.get() || self.question_is_open.get() {
            return;
        }
        match self.load_theme() {
            Ok(()) => {
                tracing::info!("theme reloaded");
                self.update_fences();
            }
            Err(problem) => self.ask(|| prompt::warn(&problem)),
        }
    }

    /// Saves the current theme under a new name, uses it, and opens it.
    fn new_theme(&self) {
        let mut created = None;
        self.ask(|| {
            while let Some(name) = prompt::ask_name("New theme", "Name of the theme:") {
                let theme = self.theme.borrow().clone();
                match theme_files::create(&self.themes_folder, &name, &theme) {
                    Ok(name) => {
                        created = Some(name);
                        return;
                    }
                    Err(problem) => prompt::warn(&problem),
                }
            }
        });
        if let Some(name) = created {
            self.choose_theme(ThemeChoice::File(name.clone()));
            self.edit_theme(&name);
        }
    }

    /// Opens a theme file in Notepad. Many PCs have no program set for JSON.
    fn edit_theme(&self, name: &str) {
        let path = theme_files::path_of(&self.themes_folder, name);
        if let Err(error) = Command::new("notepad.exe").arg(&path).spawn() {
            prompt::warn(&format!("Could not open {}.\n\n{error}", path.display()));
        }
    }

    fn open_themes_folder(&self) {
        match fs::create_dir_all(&self.themes_folder) {
            Ok(()) => shell_view::open_folder(&self.themes_folder),
            Err(error) => prompt::warn(&format!(
                "Could not create {}.\n\n{error}",
                self.themes_folder.display()
            )),
        }
    }

    fn set_hidden(&self, hidden: bool) {
        self.hidden.set(hidden);
        self.update_fences();
    }

    fn show_tray_menu(&self, at: POINT) {
        let fences = self.fences();
        let settings = self.settings.borrow().clone();
        let themes = theme_files::list(&self.themes_folder);
        let state = MenuState {
            settings: &settings,
            themes: &themes,
            has_fences: !fences.is_empty(),
            all_locked: fences.iter().all(|fence| fence.record().locked),
            hidden: self.hidden.get(),
            starts_with_windows: autostart::is_on(&self.options.startup_name),
        };
        let command = match tray::show_menu(self.controller, at, &state) {
            Ok(Some(command)) => command,
            Ok(None) => return,
            Err(error) => return tracing::warn!("could not show the tray menu: {error}"),
        };
        tracing::info!("tray command: {command:?}");
        match command {
            TrayCommand::NewFence => self.new_fence(),
            TrayCommand::LinkFolder => self.link_folder(),
            TrayCommand::AddAllFolders => self.add_all_folders(),
            TrayCommand::LockAll(locked) => {
                // Asked for again: Explorer may have restarted during the menu.
                for fence in self.fences() {
                    fence.set_locked(locked);
                }
                self.save();
            }
            TrayCommand::HideAll(hidden) => self.set_hidden(hidden),
            TrayCommand::ChooseDefaultFolder => self.ask(|| {
                if let Some(folder) = prompt::pick_folder("Choose where new kraals get their folders") {
                    self.change_settings(|settings| settings.default_folder = folder);
                }
            }),
            TrayCommand::Theme(theme) => self.choose_theme(theme),
            TrayCommand::NewTheme => self.new_theme(),
            TrayCommand::EditTheme(name) => self.edit_theme(&name),
            TrayCommand::OpenThemesFolder => self.open_themes_folder(),
            TrayCommand::Opacity(percent) => self.change_settings(|settings| settings.opacity_percent = percent),
            TrayCommand::GridSpacing(spacing) => self.change_settings(|settings| settings.grid_spacing = spacing),
            TrayCommand::StartWithWindows(on) => {
                if let Err(error) = autostart::set(&self.options.startup_name, on) {
                    prompt::warn(&format!(
                        "Could not change whether Kraal starts with Windows.\n\n{error}"
                    ));
                }
            }
            // SAFETY: only ends this thread's message loop.
            TrayCommand::Exit => unsafe { PostQuitMessage(0) },
        }
    }

    fn create_fence(&self, record: Fence) -> Result<()> {
        let owner = self
            .desktop_window()
            .ok_or_else(|| Error::new(E_FAIL, "there is no desktop window yet"))?;
        let fence = FenceWindow::create(record, self.common(), self.display.get(), owner)?;
        self.fences.borrow_mut().push(fence);
        Ok(())
    }

    /// Creates a window for every waiting fence, or for none of them.
    fn show_waiting(&self) -> Result<()> {
        let waiting = self.waiting.borrow().clone();
        for record in waiting {
            if let Err(error) = self.create_fence(record) {
                self.close_all();
                return Err(error);
            }
        }
        self.waiting.borrow_mut().clear();
        Ok(())
    }

    fn close_all(&self) {
        let fences = self.fences.take();
        for fence in &fences {
            fence.close();
        }
    }

    /// Asks for a name and adds a fence with that folder.
    fn new_fence(&self) {
        self.ask(|| {
            while let Some(name) = prompt::ask_name("New kraal", "Name of the kraal and its folder:") {
                let default_folder = self.settings.borrow().default_folder.clone();
                match folders::create(&default_folder, &name) {
                    Ok(folder) => return self.add(vec![folder]),
                    Err(problem) => prompt::warn(&problem),
                }
            }
        });
    }

    fn link_folder(&self) {
        self.ask(|| {
            if let Some(folder) = prompt::pick_folder("Choose a folder to show in a new kraal") {
                self.add(vec![folder]);
            }
        });
    }

    /// Runs `question` unless another one is already on screen.
    fn ask(&self, question: impl FnOnce()) {
        if !self.question_is_open.replace(true) {
            question();
            self.question_is_open.set(false);
        }
    }

    /// Offers a fence for each folder in the default folder that has none.
    fn add_all_folders(&self) {
        let default_folder = self.settings.borrow().default_folder.clone();
        let shown: Vec<PathBuf> = self.fences().iter().map(|fence| fence.record().folder).collect();
        self.ask(|| {
            let folders = match folders::without_fence(&default_folder, &shown) {
                Ok(folders) => folders,
                Err(error) => {
                    return prompt::warn(&format!("Could not read {}.\n\n{error}", default_folder.display()));
                }
            };
            if folders.is_empty() {
                return prompt::inform(&format!(
                    "Every folder in {} already has a kraal.",
                    default_folder.display()
                ));
            }
            let names: Vec<String> = folders.iter().map(|folder| folders::title_for(folder)).collect();
            let question = format!(
                "Add {} from {}?\n\n{}",
                if names.len() == 1 {
                    "1 kraal".to_owned()
                } else {
                    format!("{} kraals", names.len())
                },
                default_folder.display(),
                names.join("\n")
            );
            if prompt::confirm(&question) {
                self.add(folders);
            }
        });
    }

    /// Adds a fence for each folder, in free places.
    fn add(&self, folders: Vec<PathBuf>) {
        self.set_hidden(false); // Or the new fence would seem to be missing.
        let display = self.display.get();
        let taken: Vec<Rect> = self.fences().iter().map(|fence| fence.full_bounds()).collect();
        let scaled = |logical| snapping::scale(logical, display.dpi);
        let smallest = MinimumSize {
            width: scaled(SMALLEST_NEW_WIDTH),
            height: scaled(SMALLEST_NEW_HEIGHT),
        };
        let spots = snapping::free_spots(
            folders.len(),
            &taken,
            (scaled(fence_window::WIDTH), scaled(fence_window::HEIGHT)),
            smallest,
            display.area,
            scaled(self.settings.borrow().grid_spacing),
        );
        for (folder, bounds) in folders.into_iter().zip(spots) {
            let place = Place::new(bounds, display.area, display.dpi);
            let record = Fence {
                title: folders::title_for(&folder),
                folder,
                locked: false,
                rolled_up: false,
                view: ViewSettings::default(),
                places: BTreeMap::from([(display.key(), place)]),
            };
            if let Err(error) = self.create_fence(record) {
                prompt::warn(&format!("Could not create the kraal.\n\n{error}"));
                break;
            }
        }
        self.save();
    }

    fn remove(&self, window: HWND) {
        let find = |fence: &Rc<FenceWindow>| fence.window() == window;
        let Some(fence) = self.fences().into_iter().find(find) else {
            return;
        };
        let title = fence.record().title;
        let question = format!("Remove the kraal \"{title}\"?\n\nIts folder and files stay where they are.");
        self.ask(|| {
            if !prompt::confirm(&question) {
                return;
            }
            // Looked up again: Explorer may have restarted during the question.
            let position = self.fences.borrow().iter().position(find);
            if let Some(position) = position {
                let fence = self.fences.borrow_mut().remove(position);
                fence.close();
                self.save();
            }
        });
    }

    /// Writes the layout if anything has changed.
    fn save(&self) {
        let fences = self.fences();
        for fence in &fences {
            fence.update_record();
        }
        let mut records: Vec<Fence> = fences.iter().map(|fence| fence.record()).collect();
        records.extend(self.waiting.borrow().iter().cloned());
        let layout = LayoutFile {
            fences: records,
            ..LayoutFile::default()
        };
        if layout == *self.saved.borrow() {
            return;
        }
        match json_file::save(&self.layout_path, &layout) {
            Ok(()) => {
                tracing::info!("layout saved");
                *self.saved.borrow_mut() = layout;
                self.save_has_failed.set(false);
            }
            // Tried again every second, so only report the first failure.
            Err(error) if !self.save_has_failed.replace(true) => tracing::error!("could not save the layout: {error}"),
            Err(_) => {}
        }
    }

    fn watch(&self) {
        self.check_display();
        self.check_theme();
        self.save();
        self.ticks.set(self.ticks.get().wrapping_add(1));
        if self.ticks.get().is_multiple_of(FOLDER_CHECK_EVERY) {
            for fence in self.fences() {
                fence.check_folder();
            }
        }
    }

    /// Windows does not reliably tell a fence about new scaling until the fence
    /// moves, so the display itself is compared with last time.
    fn check_display(&self) {
        match Display::current(self.options.pretend_dpi) {
            Ok(display) if display != self.display.get() => {
                self.save(); // Before anything moves.
                self.display.set(display);
                for fence in self.fences() {
                    fence.display_changed(display);
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!("could not read the display settings: {error}"),
        }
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

    /// Recreates every fence. Keeps retrying, because Explorer announces its
    /// taskbar and creates its desktop window in no promised order.
    fn try_restore(&self) {
        let records: Vec<Fence> = self.fences().iter().map(|fence| fence.record()).collect();
        self.waiting.borrow_mut().extend(records);
        self.close_all();
        match self.show_waiting() {
            Ok(()) => {
                // SAFETY: the controller window belongs to this thread.
                let _ = unsafe { KillTimer(Some(self.controller), RESTORE_TIMER) };
                tracing::info!("fences restored");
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
        let fences = self.fences();
        let fence = fences
            .iter()
            .find(|fence| shell_view::is_inside(fence.window(), message.hwnd));
        fence.is_some_and(|fence| {
            !fence.is_renaming_in(message.hwnd) && fence.view().is_some_and(|view| view.translate(message))
        })
    }
}

/// A hidden top-level window that outlives the fences. It must be top level:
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
            return Err(Error::from_thread());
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
            WM_TRAY => {
                // Left click, right click, and Enter or the menu key when the
                // icon was reached with the keyboard.
                let event = lparam.0 as u32 & 0xFFFF;
                if [NIN_SELECT, NIN_SELECT | NINF_KEY, WM_CONTEXTMENU].contains(&event) {
                    app.show_tray_menu(point_from(wparam.0 as isize));
                }
            }
            WM_NEW_FENCE => app.new_fence(),
            WM_LINK_FOLDER => app.link_folder(),
            WM_ADD_ALL_FOLDERS => app.add_all_folders(),
            WM_REMOVE_FENCE => app.remove(HWND(wparam.0 as *mut _)),
            // WM_CLOSE comes from the installer, before it replaces kraal.exe. It
            // must not reach DefWindowProcW, which would only destroy this window.
            WM_EXIT | WM_CLOSE => {
                // SAFETY: only ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            WM_FENCE_LOST => {
                tracing::warn!("a fence was destroyed from outside");
                app.schedule_restore();
            }
            WM_TIMER if wparam.0 == RESTORE_TIMER => app.try_restore(),
            WM_TIMER if wparam.0 == WATCH_TIMER => app.watch(),
            WM_CHECK_DISPLAY | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => app.check_display(),
            WM_ENDSESSION if wparam.0 != 0 => app.save(), // Windows is shutting down.
            _ if message == app.taskbar_created => {
                tracing::info!("Explorer restarted (TaskbarCreated)");
                if let Some(tray_icon) = app.tray_icon.borrow().as_ref() {
                    tray_icon.show();
                }
                app.schedule_restore();
            }
            _ => {}
        }
    }
    // SAFETY: passes on exactly what the system gave us.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
