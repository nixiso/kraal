//! What the layout file holds, free of Win32 calls.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::json_file::Versioned;
use crate::snapping::{self, Rect};

const SCHEMA_VERSION: u32 = 1;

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

impl Versioned for LayoutFile {
    const VERSION: u32 = SCHEMA_VERSION;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fence {
    pub title: String,
    pub folder: PathBuf,
    #[serde(default)]
    pub locked: bool,
    /// Only the title bar shows. The places still hold the full height.
    #[serde(default)]
    pub rolled_up: bool,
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

    /// Where the title bar goes while the fence is rolled up. It can be lower
    /// than the whole fence could. `height` is in physical pixels.
    pub fn rolled_up_bounds(self, area: Rect, dpi: u32, height: i32) -> Rect {
        let [left, top, width] = [self.left, self.top, self.width].map(|n| snapping::rescale(n, self.dpi, dpi));
        let bounds = Rect {
            left: area.left + left,
            top: area.top + top,
            right: area.left + left + width,
            bottom: area.top + top + height,
        };
        snapping::fit(bounds, area, 1)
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

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };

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
    fn a_title_bar_near_the_bottom_unrolls_upwards_and_rolls_back() {
        let place = Place {
            left: 40,
            top: 960,
            width: 520,
            height: 360,
            dpi: 96,
        };
        let rolled_up = place.rolled_up_bounds(AREA, 96, 28);
        assert_eq!((rolled_up.top, rolled_up.width(), rolled_up.height()), (960, 520, 28));
        let full = place.bounds(AREA, 96, 40);
        assert_eq!(full.height(), 360);
        assert!(full.bottom <= AREA.bottom);
    }

    #[test]
    fn a_layout_from_before_rolling_up_still_loads() {
        let fence: Fence = serde_json::from_str(r#"{"title": "A", "folder": "C:\\A", "places": {}}"#).unwrap();
        assert!(!fence.rolled_up);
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
}
