//! Creates the folders behind new fences, free of Win32 calls.

use std::fs;
use std::path::{Path, PathBuf};

/// Checks a folder name against the Windows rules. The error is shown to the user.
pub fn check_name(name: &str) -> Result<&str, &'static str> {
    const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let name = name.trim();
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_uppercase();
    let is_port = |prefix| {
        let rest = stem.strip_prefix(prefix);
        rest.is_some_and(|digit| digit.len() == 1 && digit.chars().all(|c| c.is_ascii_digit() && c != '0'))
    };
    if name.is_empty() {
        Err("Type a name for the fence.")
    } else if name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c)) {
        Err(r#"A folder name cannot contain any of these: \ / : * ? " < > |"#)
    } else if name.ends_with('.') {
        Err("A folder name cannot end with a full stop.")
    } else if RESERVED.contains(&stem.as_str()) || is_port("COM") || is_port("LPT") {
        Err("Windows reserves that name. Choose another one.")
    } else if name.encode_utf16().count() > 200 {
        Err("That name is too long.")
    } else {
        Ok(name)
    }
}

/// Creates `name` under `default_folder`, or uses it if it is already there.
pub fn create(default_folder: &Path, name: &str) -> Result<PathBuf, String> {
    let name = check_name(name)?;
    // If even the folder above is missing, the drive is probably unavailable.
    // Creating the whole path then would put files in the wrong place.
    if let Some(parent) = default_folder.parent()
        && !parent.is_dir()
    {
        return Err(format!("{} is not available.", parent.display()));
    }
    let folder = default_folder.join(name);
    fs::create_dir_all(&folder).map_err(|error| format!("Could not create {}.\n\n{error}", folder.display()))?;
    Ok(folder)
}

/// The last part of the path, or the whole path for a drive such as `D:\`.
pub fn title_for(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_names_are_trimmed_and_kept() {
        assert_eq!(check_name("  Work in progress "), Ok("Work in progress"));
        assert_eq!(check_name("v1.2"), Ok("v1.2"));
        assert_eq!(check_name("Console"), Ok("Console"));
        assert_eq!(check_name("COM10"), Ok("COM10"));
    }

    #[test]
    fn bad_names_are_refused() {
        for name in [
            "", "   ", "a/b", r"..\up", "..", "what?", "dot.", "con", "NUL.txt", "com1", "a\tb",
        ] {
            assert!(check_name(name).is_err(), "{name:?}");
        }
        assert!(check_name(&"x".repeat(201)).is_err());
    }

    #[test]
    fn a_new_folder_is_created_and_an_existing_one_is_reused() {
        let root = tempfile::tempdir().unwrap();
        let default_folder = root.path().join("Portals");
        let folder = create(&default_folder, "Work").unwrap();
        fs::write(folder.join("keep.txt"), "x").unwrap();
        assert_eq!(create(&default_folder, "Work").unwrap(), folder);
        assert!(folder.join("keep.txt").exists());
    }

    #[test]
    fn nothing_is_created_when_the_drive_is_missing() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("Missing");
        assert!(create(&missing.join("Portals"), "Work").is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn titles_come_from_the_last_part() {
        assert_eq!(title_for(Path::new(r"C:\Users\Example")), "Example");
        assert_eq!(title_for(Path::new(r"D:\")), r"D:\");
    }
}
