//! Small questions and messages shown to the user.

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BS_DEFPUSHBUTTON, DLGTEMPLATE, DS_CENTER, DS_MODALFRAME, DS_SETFONT, DS_SETFOREGROUND, DialogBoxIndirectParamW,
    ES_AUTOHSCROLL, EndDialog, GWLP_USERDATA, GetDlgItemTextW, GetWindowLongPtrW, IDCANCEL, IDOK, MB_ICONINFORMATION,
    MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND, MessageBoxW, SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{HSTRING, Result, w};

const NAME_FIELD: i32 = 100;

pub fn warn(text: &str) {
    tracing::warn!("{text}");
    // SAFETY: both strings outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Kraal"),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
}

pub fn inform(text: &str) {
    let style = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND;
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Kraal"), style) };
}

/// Returns true if the user chose OK.
pub fn confirm(text: &str) -> bool {
    let style = MB_OKCANCEL | MB_ICONINFORMATION | MB_SETFOREGROUND;
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Kraal"), style) == IDOK }
}

/// Asks for the name of a new fence. `None` means cancelled.
pub fn ask_name() -> Option<String> {
    let template = name_dialog();
    let mut answer: Option<String> = None;
    // SAFETY: the template is laid out as documented and aligned to 4 bytes.
    // `answer` outlives the dialog, which is the only user of the pointer.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?.into();
        DialogBoxIndirectParamW(
            Some(instance),
            template.as_ptr().cast::<DLGTEMPLATE>(),
            None,
            Some(name_procedure),
            LPARAM(&raw mut answer as isize),
        );
    }
    answer
}

unsafe extern "system" fn name_procedure(dialog: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    // SAFETY: WM_INITDIALOG carries the pointer from `ask_name`, whose target
    // lives until the dialog has closed.
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dialog, GWLP_USERDATA, lparam.0);
                1 // Let the system focus the first field.
            }
            WM_COMMAND => {
                let button = (wparam.0 & 0xFFFF) as i32;
                if button == IDOK.0 {
                    let mut text = [0u16; 260];
                    let length = GetDlgItemTextW(dialog, NAME_FIELD, &mut text) as usize;
                    let answer = GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Option<String>;
                    if let Some(answer) = answer.as_mut() {
                        *answer = Some(String::from_utf16_lossy(&text[..length]));
                    }
                }
                if button == IDOK.0 || button == IDCANCEL.0 {
                    let _ = EndDialog(dialog, 0);
                }
                1
            }
            _ => 0,
        }
    }
}

/// Builds the dialog in memory, which avoids needing a resource compiler.
/// Stored as `u32` because Windows requires 4-byte alignment.
fn name_dialog() -> Vec<u32> {
    let mut words: Vec<u16> = Vec::new();
    let style = WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0;
    let dialog_style = (DS_SETFONT | DS_MODALFRAME | DS_CENTER | DS_SETFOREGROUND) as u32;
    push_u32(&mut words, style | dialog_style);
    push_u32(&mut words, 0); // Extended style.
    words.push(4); // Number of controls.
    words.extend([0, 0, 220, 66]); // Position and size in dialog units.
    words.extend([0, 0]); // No menu, default class.
    push_text(&mut words, "New fence");
    words.push(9); // Font size.
    push_text(&mut words, "Segoe UI");

    const BUTTON: u16 = 0x80;
    const EDIT: u16 = 0x81;
    const LABEL: u16 = 0x82;
    let field = WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32;
    let label = "Name of the fence and its folder:";
    control(&mut words, LABEL, 0, [8, 8, 204, 10], -1, label);
    control(&mut words, EDIT, field, [8, 20, 204, 13], NAME_FIELD, "");
    let default = WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32;
    control(&mut words, BUTTON, default, [108, 44, 50, 14], IDOK.0, "OK");
    control(
        &mut words,
        BUTTON,
        WS_TABSTOP.0,
        [162, 44, 50, 14],
        IDCANCEL.0,
        "Cancel",
    );

    words.resize(words.len().next_multiple_of(2), 0);
    let (pairs, _) = words.as_chunks::<2>();
    pairs
        .iter()
        .map(|[low, high]| u32::from(*low) | (u32::from(*high) << 16))
        .collect()
}

fn control(words: &mut Vec<u16>, class: u16, style: u32, place: [u16; 4], id: i32, text: &str) {
    words.resize(words.len().next_multiple_of(2), 0); // Each control starts on 4 bytes.
    push_u32(words, style | WS_CHILD.0 | WS_VISIBLE.0);
    push_u32(words, 0); // Extended style.
    words.extend(place);
    words.push(id as u16);
    words.extend([0xFFFF, class]);
    push_text(words, text);
    words.push(0); // No extra data.
}

fn push_u32(words: &mut Vec<u16>, value: u32) {
    words.extend([value as u16, (value >> 16) as u16]);
}

fn push_text(words: &mut Vec<u16>, text: &str) {
    words.extend(text.encode_utf16().chain([0]));
}

/// Lets the user pick an existing folder. `None` means cancelled.
pub fn pick_folder() -> Option<std::path::PathBuf> {
    // SAFETY: COM is initialised on this thread. The returned string is copied
    // before it is freed with the matching function.
    let picked: Result<String> = unsafe {
        (|| {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.SetTitle(w!("Choose a folder to show in a new fence"))?;
            dialog.Show(None)?;
            let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let text = path.to_string();
            CoTaskMemFree(Some(path.0.cast()));
            Ok(text?)
        })()
    };
    match picked {
        Ok(path) => Some(path.into()),
        // Cancelling is reported as an error too.
        Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => None,
        Err(error) => {
            warn(&format!("Could not choose a folder.\n\n{error}"));
            None
        }
    }
}
