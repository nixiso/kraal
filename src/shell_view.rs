//! Hosts the File Explorer view (`IExplorerBrowser`) inside a fence.

use std::path::Path;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, PROPERTYKEY, RECT, S_OK, WPARAM};
use windows::Win32::Graphics::Gdi::SetTextColor;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR,
    SetWindowTheme,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CM_COLUMNINFO, CM_ENUM_VISIBLE, CM_MASK_WIDTH, DefSubclassProc, EBO_NOBORDER, EBO_NOPERSISTVIEWSTATE,
    EBO_NOTRAVELLOG, ExplorerBrowser, FOLDERSETTINGS, FVM_CONTENT, FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_SMALLICON,
    FVM_TILE, FVO_VISTALAYOUT, FWF_NOCLIENTEDGE, FWF_NOHEADERINALLVIEWS, IColumnManager, IExplorerBrowser,
    IExplorerBrowserEvents, IExplorerBrowserEvents_Impl, IFolderView2, IFolderViewOptions, IInputObject, ILClone,
    ILFree, IShellItem, IShellView, IVisualProperties, RemoveWindowSubclass, SBSP_ABSOLUTE, SEE_MASK_IDLIST,
    SHCreateItemFromIDList, SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SICHINT_CANONICAL,
    SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SetWindowSubclass,
    ShellExecuteExW, VPCF_BACKGROUND, VPCF_SORTCOLUMN, VPCF_SUBTEXT, VPCF_TEXT, VPCF_TEXTBACKGROUND,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetParent, IsChild, MSG, PostMessageW, SW_SHOWNORMAL, WM_APP, WM_NCDESTROY,
    WM_NOTIFY,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface, PCWSTR, Ref, Result, implement, w};

use crate::layout_storage::{Column, DATE_MODIFIED, NAME, SIZE, Sort, TYPE, ViewMode, ViewSettings};
use crate::snapping::rescale;
use crate::theme::Theme;

/// Posted to the fence when the user opens a folder. `lparam` is an item ID
/// list that the receiver passes to [`open_in_explorer`].
pub const WM_OPEN_FOLDER: u32 = WM_APP + 1;
/// Posted to the fence when the view's windows exist and can be themed.
pub const WM_VIEW_READY: u32 = WM_APP + 2;

/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: tells the browser not to navigate.
const CANCELLED: HRESULT = HRESULT(0x8007_04C7_u32 as i32);

pub struct ShellView {
    browser: IExplorerBrowser,
    events_cookie: u32,
}

impl ShellView {
    /// Creates the view as a child of `parent` and shows `folder` in it. The
    /// parent gets [`WM_VIEW_READY`] when settings can be applied.
    pub fn create(parent: HWND, area: RECT, folder: &Path) -> Result<Self> {
        let settings = FOLDERSETTINGS {
            ViewMode: FVM_ICON.0 as u32,
            fFlags: (FWF_NOCLIENTEDGE | FWF_NOHEADERINALLVIEWS).0 as u32,
        };
        let path = HSTRING::from(folder);

        // SAFETY: OLE is initialised on this thread, `parent` is a live window
        // owned by this thread, and every pointer refers to a local that
        // outlives the call it is passed to.
        unsafe {
            let folder: IShellItem = SHCreateItemFromParsingName(&path, None)?;
            let browser: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
            browser.SetOptions(EBO_NOBORDER | EBO_NOPERSISTVIEWSTATE | EBO_NOTRAVELLOG)?;
            browser.Initialize(parent, &area, Some(&settings))?;
            // The modern list control ignores every documented dark setting, so
            // ask for the classic one.
            let options: IFolderViewOptions = browser.cast()?;
            options.SetFolderViewOptions(FVO_VISTALAYOUT, FVO_VISTALAYOUT)?;

            // From here on, dropping `shell_view` destroys the browser.
            let mut shell_view = Self {
                browser,
                events_cookie: 0,
            };
            let events: IExplorerBrowserEvents = BrowserEvents {
                fence: parent.0 as isize,
                folder: path,
            }
            .into();
            shell_view.events_cookie = shell_view.browser.Advise(&events)?;
            shell_view.browser.BrowseToObject(&folder, SBSP_ABSOLUTE)?;
            Ok(shell_view)
        }
    }

    pub fn set_area(&self, area: RECT) {
        // SAFETY: the browser is alive for as long as `self`.
        if let Err(error) = unsafe { self.browser.SetRect(None, area) } {
            tracing::warn!("could not resize the view: {error}");
        }
    }

    pub fn focus(&self) {
        // SAFETY: the browser is alive, and a null message is allowed here.
        let result = unsafe {
            self.browser
                .cast::<IInputObject>()
                .and_then(|input| input.UIActivateIO(true, std::ptr::null()))
        };
        if let Err(error) = result {
            tracing::warn!("could not focus the view: {error}");
        }
    }

    /// Offers a message to the view first, so F2, Delete, Ctrl+C and so on
    /// work. Returns true if the view used it.
    pub fn translate(&self, message: &MSG) -> bool {
        let Ok(input) = self.browser.cast::<IInputObject>() else {
            return false;
        };
        // The generated wrapper turns both S_OK (used) and S_FALSE (not used)
        // into Ok(()), so the method is called directly to tell them apart.
        // SAFETY: `input` is a live COM object, the function pointer comes from
        // its own table, and `message` is valid for the call.
        unsafe { (input.vtable().TranslateAcceleratorIO)(input.as_raw(), message) == S_OK }
    }

    /// Colours the list and its column header. Needed again when the view
    /// changes to details, because that creates the header.
    pub fn apply_colours(&self, fence: HWND, theme: &Theme) -> Result<()> {
        // SAFETY: the browser is alive, the strings are static, and `theme`
        // outlives EnumChildWindows, which finishes before it returns.
        unsafe {
            let visual: IVisualProperties = self.browser.GetCurrentView()?;
            for (part, colour) in [
                (VPCF_BACKGROUND, theme.background),
                (VPCF_TEXT, theme.text),
                (VPCF_SUBTEXT, theme.secondary_text),
                (VPCF_TEXTBACKGROUND, theme.background),
                (VPCF_SORTCOLUMN, theme.background),
            ] {
                visual.SetColor(part, COLORREF(colour.for_windows()))?;
            }
            visual.SetTheme(list_theme(theme), PCWSTR::null())?;
            // The return value carries no information for this function.
            let _ = EnumChildWindows(
                Some(fence),
                Some(colour_child),
                LPARAM(std::ptr::from_ref(theme) as isize),
            );
        }
        Ok(())
    }

    /// Applies the view mode, sort order and columns.
    pub fn apply(&self, settings: &ViewSettings, dpi: u32) -> Result<()> {
        let (mode, icon_size) = match settings.mode {
            ViewMode::Icons => (FVM_ICON, settings.icon_size),
            // The usual size, -1, would give medium icons here.
            ViewMode::SmallIcons => (FVM_SMALLICON, 16),
            // -1 asks for the usual size.
            ViewMode::List => (FVM_LIST, -1),
            ViewMode::Details => (FVM_DETAILS, -1),
            ViewMode::Tiles => (FVM_TILE, -1),
            ViewMode::Content => (FVM_CONTENT, -1),
        };
        let sort: Vec<SORTCOLUMN> = settings
            .sort
            .iter()
            .filter_map(|sort| {
                Some(SORTCOLUMN {
                    propkey: key_from_name(&sort.property)?,
                    direction: if sort.ascending {
                        SORT_ASCENDING
                    } else {
                        SORT_DESCENDING
                    },
                })
            })
            .collect();
        let columns: Vec<(PROPERTYKEY, i32)> = settings
            .columns
            .iter()
            .filter_map(|column| Some((key_from_name(&column.property)?, column.width)))
            .collect();

        // SAFETY: the browser is alive, and every pointer refers to a local
        // that outlives its call.
        unsafe {
            let view: IFolderView2 = self.browser.GetCurrentView()?;
            view.SetViewModeAndIconSize(mode, icon_size)?;
            if !sort.is_empty() {
                view.SetSortColumns(&sort)?;
            }
            if !columns.is_empty() {
                let manager: IColumnManager = view.cast()?;
                let keys: Vec<PROPERTYKEY> = columns.iter().map(|(key, _)| *key).collect();
                manager.SetColumns(&keys)?;
                for (key, width) in &columns {
                    let info = CM_COLUMNINFO {
                        cbSize: size_of::<CM_COLUMNINFO>() as u32,
                        dwMask: CM_MASK_WIDTH.0 as u32,
                        uWidth: rescale(*width, 96, dpi).max(1) as u32,
                        ..Default::default()
                    };
                    manager.SetColumnInfo(key, &info)?;
                }
            }
        }
        Ok(())
    }

    /// Reads back what the user sees now, including changes made with the
    /// view's own menu, the column header or Ctrl and the mouse wheel.
    pub fn read(&self, dpi: u32) -> Result<ViewSettings> {
        // SAFETY: the browser is alive, and every pointer refers to a local
        // that outlives its call.
        unsafe {
            let view: IFolderView2 = self.browser.GetCurrentView()?;
            let (mut mode, mut icon_size) = (FVM_ICON, 0);
            view.GetViewModeAndIconSize(&mut mode, &mut icon_size)?;

            let mut sort = vec![SORTCOLUMN::default(); view.GetSortColumnCount()?.max(0) as usize];
            if !sort.is_empty() {
                view.GetSortColumns(&mut sort)?;
            }

            let manager: IColumnManager = view.cast()?;
            let mut keys = vec![PROPERTYKEY::default(); manager.GetColumnCount(CM_ENUM_VISIBLE)? as usize];
            if !keys.is_empty() {
                manager.GetColumns(CM_ENUM_VISIBLE, &mut keys)?;
            }
            let mut columns = Vec::new();
            for key in &keys {
                let mut info = CM_COLUMNINFO {
                    cbSize: size_of::<CM_COLUMNINFO>() as u32,
                    dwMask: CM_MASK_WIDTH.0 as u32,
                    ..Default::default()
                };
                manager.GetColumnInfo(key, &mut info)?;
                columns.push(Column {
                    property: name_from_key(key),
                    width: rescale(info.uWidth as i32, dpi, 96),
                });
            }

            Ok(ViewSettings {
                mode: match mode {
                    FVM_SMALLICON => ViewMode::SmallIcons,
                    FVM_LIST => ViewMode::List,
                    FVM_DETAILS => ViewMode::Details,
                    FVM_TILE => ViewMode::Tiles,
                    FVM_CONTENT => ViewMode::Content,
                    _ => ViewMode::Icons,
                },
                icon_size,
                sort: sort
                    .iter()
                    .map(|sort| Sort {
                        property: name_from_key(&sort.propkey),
                        ascending: sort.direction == SORT_ASCENDING,
                    })
                    .collect(),
                columns,
            })
        }
    }
}

/// The property set that holds a file's name, type, size and dates.
const STORAGE: GUID = GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac);
/// Readable names for the properties most people use.
const KNOWN_PROPERTIES: [(&str, u32); 4] = [(NAME, 10), (DATE_MODIFIED, 14), (TYPE, 4), (SIZE, 12)];

fn key_from_name(name: &str) -> Option<PROPERTYKEY> {
    if let Some((_, pid)) = KNOWN_PROPERTIES.iter().find(|(known, _)| *known == name) {
        return Some(PROPERTYKEY {
            fmtid: STORAGE,
            pid: *pid,
        });
    }
    let (format, pid) = name.split_once('/')?;
    let digits = format.replace('-', "");
    (digits.len() == 32).then_some(())?;
    Some(PROPERTYKEY {
        fmtid: GUID::from_u128(u128::from_str_radix(&digits, 16).ok()?),
        pid: pid.parse().ok()?,
    })
}

fn name_from_key(key: &PROPERTYKEY) -> String {
    let known = KNOWN_PROPERTIES
        .iter()
        .find(|(_, pid)| key.fmtid == STORAGE && key.pid == *pid);
    match known {
        Some((name, _)) => (*name).to_owned(),
        None => format!("{:?}/{}", key.fmtid, key.pid),
    }
}

impl Drop for ShellView {
    fn drop(&mut self) {
        // SAFETY: called once, on the thread that created the browser. Both
        // calls only report failure if the browser is already gone.
        unsafe {
            if self.events_cookie != 0 {
                let _ = self.browser.Unadvise(self.events_cookie);
            }
            let _ = self.browser.Destroy();
        }
    }
}

/// Is `window` inside `fence`?
pub fn is_inside(fence: HWND, window: HWND) -> bool {
    // SAFETY: IsChild accepts any handle, including stale ones.
    unsafe { IsChild(fence, window).as_bool() }
}

/// Scroll bars, selection and so on.
fn list_theme(theme: &Theme) -> PCWSTR {
    if theme.is_dark() {
        w!("DarkMode_Explorer")
    } else {
        w!("Explorer")
    }
}

unsafe extern "system" fn colour_child(window: HWND, lparam: LPARAM) -> BOOL {
    let mut buffer = [0u16; 64];
    // SAFETY: the system passes a live child window, the buffer is local, and
    // `apply_colours` passes a pointer to a live theme.
    unsafe {
        let theme = &*(lparam.0 as *const Theme);
        let length = GetClassNameW(window, &mut buffer) as usize;
        let is_header = String::from_utf16_lossy(&buffer[..length]) == "SysHeader32";
        let window_theme = match (is_header, theme.is_dark()) {
            (true, true) => w!("DarkMode_ItemsView"),
            (true, false) => w!("ItemsView"),
            (false, _) => list_theme(theme),
        };
        let _ = SetWindowTheme(window, window_theme, PCWSTR::null()); // Without it, only scroll bars look wrong.
        if is_header && let Ok(list) = GetParent(window) {
            // The dark header theme leaves the text black. The header asks its
            // parent for colours, so the list is where to answer. Adding the
            // same procedure again only replaces the colour.
            let _ = SetWindowSubclass(list, Some(list_procedure), 1, theme.text.for_windows() as usize);
        }
    }
    BOOL(1) // Keep enumerating.
}

/// Sits in front of the list's own window procedure to colour header text.
unsafe extern "system" fn list_procedure(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    text_colour: usize,
) -> LRESULT {
    // SAFETY: WM_NOTIFY carries an NMHDR, and for NM_CUSTOMDRAW from a header
    // that is the start of an NMCUSTOMDRAW. Everything else is passed on as is.
    unsafe {
        if message == WM_NOTIFY && (*(lparam.0 as *const NMHDR)).code == NM_CUSTOMDRAW {
            let draw = &*(lparam.0 as *const NMCUSTOMDRAW);
            if draw.dwDrawStage == CDDS_PREPAINT {
                return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
            }
            if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                SetTextColor(draw.hdc, COLORREF(text_colour as u32));
                return LRESULT(CDRF_NEWFONT as isize);
            }
        }
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(list, Some(list_procedure), id);
        }
        DefSubclassProc(list, message, wparam, lparam)
    }
}

/// Opens a folder in its own window and frees `id_list`. Windows picks the
/// program: File Explorer, unless the user has registered another one.
///
/// # Safety
/// `id_list` must come from a [`WM_OPEN_FOLDER`] message and be used only once.
pub unsafe fn open_id_list(id_list: *mut ITEMIDLIST) {
    open(SHELLEXECUTEINFOW {
        fMask: SEE_MASK_IDLIST,
        lpIDList: id_list.cast(),
        ..Default::default()
    });
    // SAFETY: the caller hands over the list, and `open` has finished with it.
    unsafe { ILFree(Some(id_list)) };
}

/// Opens a folder in its own window, as above.
pub fn open_folder(folder: &Path) {
    let path = HSTRING::from(folder);
    open(SHELLEXECUTEINFOW {
        lpFile: PCWSTR(path.as_ptr()),
        ..Default::default()
    });
}

/// The pointers in `info` must be valid for this call.
fn open(info: SHELLEXECUTEINFOW) {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        lpVerb: w!("open"),
        nShow: SW_SHOWNORMAL.0,
        ..info
    };
    // SAFETY: both callers in this file keep their pointers valid.
    let result = unsafe { ShellExecuteExW(&mut info) };
    tracing::info!("asked Windows to open a folder -> {result:?}");
}

/// `implement` requires thread-safe fields, so this holds plain data rather
/// than a window handle and a COM pointer. `Agile = false` makes COM deliver
/// calls on the UI thread.
#[implement(IExplorerBrowserEvents, Agile = false)]
struct BrowserEvents {
    /// The fence's window handle, as a number.
    fence: isize,
    folder: HSTRING,
}

impl BrowserEvents {
    fn fence(&self) -> HWND {
        HWND(self.fence as *mut _)
    }

    fn is_own_folder(&self, id_list: *const ITEMIDLIST) -> Result<bool> {
        // SAFETY: the browser passes a valid absolute list for this call.
        unsafe {
            let own: IShellItem = SHCreateItemFromParsingName(&self.folder, None)?;
            let target: IShellItem = SHCreateItemFromIDList(id_list)?;
            let how = (SICHINT_CANONICAL.0 | SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL.0) as u32;
            // Compare gives 0 for "same". Different items may be reported as an
            // S_FALSE success or as an error, so only an exact 0 counts.
            Ok(own.Compare(&target, how).is_ok_and(|order| order == 0))
        }
    }
}

impl IExplorerBrowserEvents_Impl for BrowserEvents_Impl {
    fn OnNavigationPending(&self, id_list: *const ITEMIDLIST) -> Result<()> {
        let own = self.is_own_folder(id_list);
        tracing::info!("navigation requested, own folder: {own:?}");
        if own? {
            return Ok(());
        }
        // Opening happens later, from the message loop, because starting
        // Explorer inside this callback could re-enter the browser.
        // SAFETY: ILClone copies the list. The copy is owned by the message, or
        // freed here if the message could not be posted.
        unsafe {
            let copy = ILClone(id_list);
            if PostMessageW(Some(self.fence()), WM_OPEN_FOLDER, WPARAM(0), LPARAM(copy as isize)).is_err() {
                ILFree(Some(copy));
            }
        }
        Err(CANCELLED.into())
    }

    fn OnViewCreated(&self, _: Ref<IShellView>) -> Result<()> {
        Ok(())
    }

    fn OnNavigationComplete(&self, _: *const ITEMIDLIST) -> Result<()> {
        // SAFETY: posting to a window handle is safe even if it has gone.
        unsafe { PostMessageW(Some(self.fence()), WM_VIEW_READY, WPARAM(0), LPARAM(0)) }
    }

    fn OnNavigationFailed(&self, _: *const ITEMIDLIST) -> Result<()> {
        // Also raised after we refuse a navigation, so not always a fault.
        tracing::info!("a navigation did not complete");
        Ok(())
    }
}
