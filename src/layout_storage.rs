//! Reads and writes the fences as JSON, free of Win32 calls.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::snapping::{self, Rect};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutFile {
    pub schema_version: u32,
    pub fences: Vec<Fence>,
}

impl Default for LayoutFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            fences: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fence {
    pub title: String,
    pub folder: PathBuf,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub view: ViewSettings,
    /// One position for each primary display resolution, keyed like `1920x1080`.
    pub places: BTreeMap<String, Place>,
}

/// A position in physical pixels, measured from the work area's top left
/// corner. Keeping the DPI it was made at means that nothing is rounded unless
/// the scaling really is different.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
}

impl Place {
    pub fn new(bounds: Rect, area: Rect, dpi: u32) -> Self {
        Self {
            left: bounds.left - area.left,
            top: bounds.top - area.top,
            width: bounds.width(),
            height: bounds.height(),
            dpi,
        }
    }

    /// Where this puts a fence now. It is always inside `area`. If it was on the
    /// grid when it was saved, it is on the grid at the new scaling too.
    pub fn bounds(self, area: Rect, dpi: u32, grid_spacing: u32) -> Rect {
        let edges = [self.left, self.top, self.left + self.width, self.top + self.height];
        let old_spacing = snapping::scale(grid_spacing, self.dpi);
        let was_on_grid = edges.iter().all(|edge| edge % old_spacing == 0);
        let [left, top, right, bottom] = edges.map(|edge| snapping::rescale(edge, self.dpi, dpi));
        let bounds = Rect {
            left: area.left + left,
            top: area.top + top,
            right: area.left + right,
            bottom: area.top + bottom,
        };
        let spacing = if was_on_grid {
            snapping::scale(grid_spacing, dpi)
        } else {
            1
        };
        snapping::fit(bounds, area, spacing)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    Icons,
    SmallIcons,
    List,
    Details,
    Tiles,
    Content,
}

/// How a fence shows its files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewSettings {
    pub mode: ViewMode,
    /// Only used by the `icons` mode: 48, 96 and 256 are the usual sizes.
    pub icon_size: i32,
    /// The first entry matters most.
    pub sort: Vec<Sort>,
    /// Details view columns, from left to right.
    pub columns: Vec<Column>,
}

/// `property` is one of the names in this module, or a Windows property key
/// written as `format-id/number`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sort {
    pub property: String,
    pub ascending: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub property: String,
    /// In logical pixels.
    pub width: i32,
}

pub const NAME: &str = "name";
pub const DATE_MODIFIED: &str = "date_modified";
pub const TYPE: &str = "type";
pub const SIZE: &str = "size";

impl Default for ViewSettings {
    fn default() -> Self {
        let column = |property: &str, width| Column {
            property: property.to_owned(),
            width,
        };
        Self {
            mode: ViewMode::Icons,
            icon_size: 48,
            sort: vec![Sort {
                property: NAME.to_owned(),
                ascending: true,
            }],
            columns: vec![
                column(NAME, 200),
                column(DATE_MODIFIED, 130),
                column(TYPE, 120),
                column(SIZE, 80),
            ],
        }
    }
}

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// The file is there but is not a valid layout.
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

    const AREA: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };

    fn sample(title: &str) -> LayoutFile {
        let place = Place {
            left: 40,
            top: 80,
            width: 400,
            height: 320,
            dpi: 96,
        };
        LayoutFile {
            fences: vec![Fence {
                title: title.into(),
                folder: r"C:\Example".into(),
                locked: true,
                view: ViewSettings::default(),
                places: BTreeMap::from([("1920x1080".into(), place)]),
            }],
            ..LayoutFile::default()
        }
    }

    #[test]
    fn a_place_survives_a_change_of_scaling_and_back() {
        let bounds = Rect {
            left: 1360,
            top: 40,
            right: 1880,
            bottom: 400,
        };
        let place = Place::new(bounds, AREA, 96);
        // At 150% it no longer fits where it was, so it moves inside.
        let larger = place.bounds(AREA, 144, 40);
        assert_eq!((larger.width(), larger.height()), (780, 540));
        assert!(larger.right <= AREA.right);
        assert!(
            [larger.left, larger.top, larger.right]
                .iter()
                .all(|edge| edge % 60 == 0)
        );
        // The saved place has not changed, so going back restores it exactly.
        assert_eq!(place.bounds(AREA, 96, 40), bounds);
    }

    #[test]
    fn a_place_off_the_grid_stays_exactly_there() {
        for dpi in [96, 120, 144, 168] {
            let bounds = Rect {
                left: 33,
                top: 47,
                right: 501,
                bottom: 333,
            };
            assert_eq!(Place::new(bounds, AREA, dpi).bounds(AREA, dpi, 40), bounds);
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
