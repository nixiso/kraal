//! Reads and writes Kraal's JSON files, free of Win32 calls.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// A file with a `schema_version` field.
pub trait Versioned: Default + Serialize + DeserializeOwned {
    /// The newest version this program understands.
    const VERSION: u32;
}

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// The file is there but is not valid.
    Unreadable(String),
    /// Written by a newer Kraal, so it must be left alone.
    NewerSchema(u32),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Unreadable(why) => write!(f, "the file is damaged ({why})"),
            Self::NewerSchema(version) => write!(f, "the file is from a newer version of Kraal (format {version})"),
        }
    }
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Loads a file, falling back to the backup. Defaults are returned only
/// when neither file exists, so damage is never mistaken for a first run.
pub fn load<T: Versioned>(path: &Path) -> Result<T, StorageError> {
    let main_result = read::<T>(path);
    if let Ok(Some(value)) = main_result {
        return Ok(value);
    }
    if let Err(error @ StorageError::NewerSchema(_)) = main_result {
        return Err(error);
    }
    match (main_result, read::<T>(&with_suffix(path, ".bak"))) {
        (_, Ok(Some(backup))) => Ok(backup),
        (Ok(None), Ok(None)) => Ok(T::default()),
        (Err(error), _) | (Ok(_), Err(error)) => Err(error),
        // The first `if` already returned for a readable main file.
        (Ok(Some(value)), Ok(None)) => Ok(value),
    }
}

/// Saves atomically: write a temporary file, then rename it over the old one.
/// A good old file becomes the backup. A damaged one is kept beside it.
pub fn save<T: Versioned>(path: &Path, value: &T) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match read::<T>(path) {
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

    let json = serde_json::to_string_pretty(value).map_err(|e| StorageError::Io(e.into()))?;
    let temporary = with_suffix(path, ".tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)?;
    Ok(())
}

/// Reads one file, without falling back to a backup. `None` if it is missing.
pub fn read<T: Versioned>(path: &Path) -> Result<Option<T>, StorageError> {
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
    if version > T::VERSION {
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

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sample {
        schema_version: u32,
        text: String,
    }

    impl Default for Sample {
        fn default() -> Self {
            sample("default")
        }
    }

    impl Versioned for Sample {
        const VERSION: u32 = 1;
    }

    fn sample(text: &str) -> Sample {
        Sample {
            schema_version: 1,
            text: text.to_owned(),
        }
    }

    #[test]
    fn first_run_gives_defaults() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            load::<Sample>(&folder.path().join("sample.json")).unwrap(),
            Sample::default()
        );
    }

    #[test]
    fn saved_layout_loads_again_and_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("sample.json");
        save(&path, &sample("One")).unwrap();
        assert_eq!(load::<Sample>(&path).unwrap(), sample("One"));
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    #[test]
    fn damaged_file_falls_back_to_the_backup_and_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.json");
        save(&path, &sample("One")).unwrap();
        save(&path, &sample("Two")).unwrap();
        fs::write(&path, "{ damaged").unwrap();
        assert_eq!(load::<Sample>(&path).unwrap(), sample("One"));

        save(&path, &sample("Three")).unwrap();
        assert_eq!(load::<Sample>(&path).unwrap(), sample("Three"));
        assert_eq!(
            fs::read_to_string(with_suffix(&path, ".damaged-1")).unwrap(),
            "{ damaged"
        );
        assert_eq!(
            read::<Sample>(&with_suffix(&path, ".bak")).unwrap(),
            Some(sample("One"))
        );
    }

    #[test]
    fn damaged_file_without_a_backup_is_an_error_not_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.json");
        fs::write(&path, "{ damaged").unwrap();
        assert!(matches!(load::<Sample>(&path), Err(StorageError::Unreadable(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ damaged");
    }

    #[test]
    fn newer_file_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.json");
        let newer = r#"{"schema_version": 99, "something_new": true}"#;
        fs::write(&path, newer).unwrap();
        assert!(matches!(load::<Sample>(&path), Err(StorageError::NewerSchema(99))));
        assert!(matches!(
            save(&path, &sample("One")),
            Err(StorageError::NewerSchema(99))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);
    }
}
