//! Creates the temporary folder shown in milestone 1. Removed in milestone 3.

use std::path::{Path, PathBuf};
use std::{fs, io};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

/// Creates `%TEMP%\Kraal test folder` with a few samples. Existing files are kept.
pub fn create() -> io::Result<PathBuf> {
    let folder = std::env::temp_dir().join("Kraal test folder");
    let subfolder = folder.join("Subfolder");
    fs::create_dir_all(&subfolder)?;
    for (name, text) in [
        ("Notes.txt", "Sample text file.\r\n"),
        ("Budget.csv", "item,cost\r\nfence,1\r\n"),
        ("Subfolder/Inside.txt", "Inside the subfolder.\r\n"),
    ] {
        let path = folder.join(name);
        if !path.exists() {
            fs::write(path, text)?;
        }
    }
    let shortcut = folder.join("Shortcut to Subfolder.lnk");
    if !shortcut.exists() {
        create_shortcut(&shortcut, &subfolder).map_err(io::Error::other)?;
    }
    Ok(folder)
}

fn create_shortcut(shortcut: &Path, target: &Path) -> windows::core::Result<()> {
    // SAFETY: COM is initialised on this thread before `create` is called, and
    // both strings outlive the calls that read them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut), true)
    }
}
