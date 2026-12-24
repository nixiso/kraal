//! The user's own themes: one JSON file for each, free of Win32 calls.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::folders::check_name;
use crate::json_file::{self, StorageError};
use crate::theme::Theme;

pub fn path_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.json"))
}

/// The names of the themes in `folder`, sorted. Empty if there is no folder yet.
pub fn list(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && path.is_file())
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub fn load(folder: &Path, name: &str) -> Result<Theme, StorageError> {
    match json_file::read::<Theme>(&path_of(folder, name))? {
        Some(theme) => Ok(theme.within_limits()),
        None => Err(io::Error::new(io::ErrorKind::NotFound, "the file does not exist").into()),
    }
}

/// Saves a copy of `theme` under a new name, and returns that name. The error
/// is shown to the user.
pub fn create(folder: &Path, name: &str, theme: &Theme) -> Result<String, String> {
    let name = check_name(name)?;
    let path = path_of(folder, name);
    if path.exists() {
        return Err(format!("There is already a theme called \"{name}\"."));
    }
    json_file::save(&path, &theme.as_template())
        .map_err(|error| format!("Could not save {}.\n\n{error}", path.display()))?;
    Ok(name.to_owned())
}

/// `None` if the file is missing.
pub fn modified(folder: &Path, name: &str) -> Option<SystemTime> {
    fs::metadata(path_of(folder, name))
        .and_then(|details| details.modified())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_theme_is_listed_and_loads_again() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("themes");
        assert!(list(&folder).is_empty());
        assert_eq!(create(&folder, " night ", &Theme::black()).unwrap(), "night");
        create(&folder, "Day", &Theme::light()).unwrap();
        fs::write(folder.join("notes.txt"), "x").unwrap();
        assert_eq!(list(&folder), ["Day", "night"]);
        assert_eq!(load(&folder, "night").unwrap(), Theme::black().as_template());
        assert!(modified(&folder, "night").is_some());
    }

    #[test]
    fn an_existing_theme_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        create(root.path(), "Mine", &Theme::black()).unwrap();
        assert!(create(root.path(), "mine", &Theme::light()).is_err());
        assert!(create(root.path(), "a/b", &Theme::light()).is_err());
        assert_eq!(load(root.path(), "Mine").unwrap(), Theme::black().as_template());
    }

    #[test]
    fn a_missing_or_damaged_theme_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        assert!(load(root.path(), "Missing").is_err());
        fs::write(path_of(root.path(), "Bad"), r#"{"schema_version": 1, "text": "red"}"#).unwrap();
        let error = load(root.path(), "Bad").unwrap_err().to_string();
        assert!(error.contains("not a colour"), "{error}");
    }
}
