//! "Start with Windows": an entry in the user's own Run key in the registry.

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

/// The command Windows should run: this program's path, in quotes.
fn command() -> Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

/// True if Windows starts this copy of Kraal. An entry for a copy somewhere
/// else does not count, so choosing the menu item then repairs it.
pub fn is_on(name: &str) -> bool {
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: `bytes` holds the size of `buffer`, and both outlive the call.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    let length = (bytes as usize / 2).saturating_sub(1); // Leave out the final zero.
    result.is_ok()
        && command().is_ok_and(|command| String::from_utf16_lossy(&buffer[..length]).eq_ignore_ascii_case(&command))
}

pub fn set(name: &str, on: bool) -> Result<()> {
    let name = HSTRING::from(name);
    if on {
        let text: Vec<u16> = command()?.encode_utf16().chain([0]).collect();
        // SAFETY: the size given is the size of `text`, including the final zero.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &name,
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                size_of_val(text.as_slice()) as u32,
            )
        }
        .ok()
    } else {
        // SAFETY: both names outlive the call.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &name) };
        if result == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            result.ok()
        }
    }
}
