//! Reads and writes fence layouts as JSON, free of Win32 calls.
//! Wired to the app in milestone 3.
#![allow(dead_code)] // Only the unit tests use this module until milestone 3.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutFile {
    pub schema_version: u32,
    /// Fences for each primary display resolution, keyed like `1920x1080`.
    pub layouts: BTreeMap<String, Vec<Fence>>,
}

impl Default for LayoutFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            layouts: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fence {
    pub title: String,
    pub folder: PathBuf,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub locked: bool,
}

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// The file is there but is not a valid layout.
    Unreadable(String),
    /// Written by a newer Kraal, so it must be left alone.
    NewerSchema(u32),
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Loads the layout, falling back to the backup. Defaults are returned only
/// when neither file exists, so damage is never mistaken for a first run.
pub fn load(path: &Path) -> Result<LayoutFile, StorageError> {
    let main_result = read(path);
    if let Ok(Some(layout)) = main_result {
        return Ok(layout);
    }
    if let Err(error @ StorageError::NewerSchema(_)) = main_result {
        return Err(error);
    }
    match (main_result, read(&with_suffix(path, ".bak"))) {
        (_, Ok(Some(backup))) => Ok(backup),
        (Ok(None), Ok(None)) => Ok(LayoutFile::default()),
        (Err(error), _) | (Ok(_), Err(error)) => Err(error),
        // The first `if` already returned for a readable main file.
        (Ok(Some(layout)), Ok(None)) => Ok(layout),
    }
}

/// Saves atomically: write a temporary file, then rename it over the old one.
/// A good old file becomes the backup. A damaged one is kept beside it.
pub fn save(path: &Path, layout: &LayoutFile) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match read(path) {
        Ok(None) => {}
        Ok(Some(_)) => {
            // Copied through a temporary name so the backup is never half written.
            let partial_backup = with_suffix(path, ".bak.tmp");
            fs::copy(path, &partial_backup)?;
            fs::rename(partial_backup, with_suffix(path, ".bak"))?;
        }
        Err(StorageError::Unreadable(_)) => {
            let kept = (1..)
                .map(|n| with_suffix(path, &format!(".damaged-{n}")))
                .find(|p| !p.exists());
            fs::copy(path, kept.expect("the range is endless"))?;
        }
        Err(error) => return Err(error),
    }

    let json = serde_json::to_string_pretty(layout).map_err(|e| StorageError::Io(e.into()))?;
    let temporary = with_suffix(path, ".tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)?;
    Ok(())
}

fn read(path: &Path) -> Result<Option<LayoutFile>, StorageError> {
    #[derive(Deserialize)]
    struct VersionOnly {
        schema_version: u32,
    }

    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let unreadable = |error: serde_json::Error| StorageError::Unreadable(error.to_string());
    // Check the version first: a newer file may not match today's structure.
    let version = serde_json::from_slice::<VersionOnly>(&bytes)
        .map_err(unreadable)?
        .schema_version;
    if version > SCHEMA_VERSION {
        return Err(StorageError::NewerSchema(version));
    }
    serde_json::from_slice(&bytes).map(Some).map_err(unreadable)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(title: &str) -> LayoutFile {
        let fence = Fence {
            title: title.into(),
            folder: r"C:\Example".into(),
            left: 20,
            top: 40,
            width: 400,
            height: 300,
            locked: false,
        };
        LayoutFile {
            layouts: BTreeMap::from([("1920x1080".into(), vec![fence])]),
            ..LayoutFile::default()
        }
    }

    #[test]
    fn first_run_gives_defaults() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(load(&folder.path().join("layout.json")).unwrap(), LayoutFile::default());
    }

    #[test]
    fn saved_layout_loads_again_and_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("layout.json");
        save(&path, &sample("One")).unwrap();
        assert_eq!(load(&path).unwrap(), sample("One"));
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    #[test]
    fn damaged_file_falls_back_to_the_backup_and_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("layout.json");
        save(&path, &sample("One")).unwrap();
        save(&path, &sample("Two")).unwrap();
        fs::write(&path, "{ damaged").unwrap();
        assert_eq!(load(&path).unwrap(), sample("One"));

        save(&path, &sample("Three")).unwrap();
        assert_eq!(load(&path).unwrap(), sample("Three"));
        assert_eq!(
            fs::read_to_string(with_suffix(&path, ".damaged-1")).unwrap(),
            "{ damaged"
        );
        assert_eq!(read(&with_suffix(&path, ".bak")).unwrap(), Some(sample("One")));
    }

    #[test]
    fn damaged_file_without_a_backup_is_an_error_not_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("layout.json");
        fs::write(&path, "{ damaged").unwrap();
        assert!(matches!(load(&path), Err(StorageError::Unreadable(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ damaged");
    }

    #[test]
    fn newer_file_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("layout.json");
        let newer = r#"{"schema_version": 99, "something_new": true}"#;
        fs::write(&path, newer).unwrap();
        assert!(matches!(load(&path), Err(StorageError::NewerSchema(99))));
        assert!(matches!(
            save(&path, &sample("One")),
            Err(StorageError::NewerSchema(99))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);
    }
}
