//! Move, resize and grid arithmetic, free of Win32 calls.
//!
//! A spacing of 1 means "no snapping": every pixel is a grid line, and only the
//! work-area limits still apply.

/// Edges in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
}

/// Which edges the user is dragging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

/// Converts a spacing in logical pixels (96 DPI) to physical pixels.
pub fn scale(logical: u32, dpi: u32) -> i32 {
    let physical = (u64::from(logical) * u64::from(dpi) + 48) / 96;
    i32::try_from(physical).unwrap_or(i32::MAX).max(1)
}

/// Converts a length in physical pixels from one DPI to another.
pub fn rescale(value: i32, from_dpi: u32, to_dpi: u32) -> i32 {
    let (from, to) = (i64::from(from_dpi.max(1)), i64::from(to_dpi));
    let converted = (i64::from(value) * to * 2 + from).div_euclid(from * 2);
    i32::try_from(converted).unwrap_or(i32::MAX)
}

/// Rounds `value` to the nearest grid line. Lines start at `origin`.
pub fn snap(value: i32, origin: i32, spacing: i32) -> i32 {
    origin + (value - origin + spacing / 2).div_euclid(spacing) * spacing
}

/// Snaps the top-left corner, keeps the size, and stays inside `area`.
pub fn snap_move(rect: Rect, area: Rect, spacing: i32) -> Rect {
    let left = keep_inside(
        snap(rect.left, area.left, spacing),
        rect.width(),
        area.left,
        area.right,
        spacing,
    );
    let top = keep_inside(
        snap(rect.top, area.top, spacing),
        rect.height(),
        area.top,
        area.bottom,
        spacing,
    );
    Rect {
        left,
        top,
        right: left + rect.width(),
        bottom: top + rect.height(),
    }
}

/// Pulls `start` back to the last grid line at which `length` still fits.
fn keep_inside(start: i32, length: i32, low: i32, high: i32, spacing: i32) -> i32 {
    let last_line = low + (high - length - low).max(0) / spacing * spacing;
    start.clamp(low, last_line)
}

/// The smallest size a fence may be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MinimumSize {
    pub width: i32,
    pub height: i32,
}

/// Snaps only the dragged edges. The result keeps at least the minimum size
/// and stays inside `area`.
pub fn snap_resize(rect: Rect, dragged: Edges, area: Rect, spacing: i32, minimum: MinimumSize) -> Rect {
    let mut result = rect;
    if dragged.left {
        let limit = snap_down(rect.right - minimum.width, area.left, spacing);
        result.left = snap(rect.left, area.left, spacing).min(limit).max(area.left);
    }
    if dragged.right {
        let limit = snap_up(rect.left + minimum.width, area.left, spacing);
        let last_column = snap_down(area.right, area.left, spacing);
        result.right = snap(rect.right, area.left, spacing).max(limit).min(last_column);
    }
    if dragged.top {
        let limit = snap_down(rect.bottom - minimum.height, area.top, spacing);
        result.top = snap(rect.top, area.top, spacing).min(limit).max(area.top);
    }
    if dragged.bottom {
        let limit = snap_up(rect.top + minimum.height, area.top, spacing);
        let last_row = snap_down(area.bottom, area.top, spacing);
        result.bottom = snap(rect.bottom, area.top, spacing).max(limit).min(last_row);
    }
    result
}

/// Fits a fence into a work area that has changed: shrinks it if it is too
/// large, then moves it inside. All four edges end up on the grid.
pub fn fit(rect: Rect, area: Rect, spacing: i32) -> Rect {
    let width = snap(rect.width(), 0, spacing).clamp(spacing, snap_down(area.width(), 0, spacing).max(spacing));
    let height = snap(rect.height(), 0, spacing).clamp(spacing, snap_down(area.height(), 0, spacing).max(spacing));
    let sized = Rect {
        right: rect.left + width,
        bottom: rect.top + height,
        ..rect
    };
    snap_move(sized, area, spacing)
}

/// The top right corner, with one empty grid cell around the outside.
fn first_spot(width: i32, height: i32, area: Rect, spacing: i32) -> Rect {
    let left = area.right - width - spacing;
    let top = area.top + spacing;
    let spot = Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    snap_move(spot, area, spacing)
}

/// Looks down each column, starting from the right.
fn find_free(taken: &[Rect], width: i32, height: i32, area: Rect, spacing: i32) -> Option<Rect> {
    let overlaps = |a: Rect, b: &Rect| a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    let first = first_spot(width, height, area, spacing);
    let mut column = first;
    while column.left >= area.left {
        let mut spot = column;
        while spot.bottom <= area.bottom {
            if !taken.iter().any(|fence| overlaps(spot, fence)) {
                return Some(spot);
            }
            spot = moved_by(spot, 0, spacing);
        }
        column = moved_by(column, -spacing, 0);
    }
    None
}

/// Finds room for several new fences of one size. Starts at `width` by `height`
/// and shrinks until they all fit. If even `smallest` does not fit, the ones
/// left over share the top right corner.
pub fn free_spots(
    count: usize,
    taken: &[Rect],
    (width, height): (i32, i32),
    smallest: MinimumSize,
    area: Rect,
    spacing: i32,
) -> Vec<Rect> {
    let mut size = (snap(width, 0, spacing), snap(height, 0, spacing));
    loop {
        let mut all = taken.to_vec();
        while all.len() < taken.len() + count {
            match find_free(&all, size.0, size.1, area, spacing) {
                Some(spot) => all.push(spot),
                None => break,
            }
        }
        let next_width = size.0 - spacing;
        // Keeps the shape, as far as the grid allows.
        let next = (next_width, snap(next_width * height / width, 0, spacing));
        let can_shrink = next.0 >= smallest.width && next.1 >= smallest.height;
        if all.len() == taken.len() + count || !can_shrink {
            let mut spots = all.split_off(taken.len());
            spots.resize(count, first_spot(size.0, size.1, area, spacing));
            return spots;
        }
        size = next;
    }
}

/// Shifts the whole rectangle.
pub fn moved_by(rect: Rect, x: i32, y: i32) -> Rect {
    Rect {
        left: rect.left + x,
        top: rect.top + y,
        right: rect.right + x,
        bottom: rect.bottom + y,
    }
}

/// Shifts only the dragged edges.
pub fn resized_by(rect: Rect, dragged: Edges, x: i32, y: i32) -> Rect {
    let mut result = rect;
    if dragged.left {
        result.left += x;
    }
    if dragged.right {
        result.right += x;
    }
    if dragged.top {
        result.top += y;
    }
    if dragged.bottom {
        result.bottom += y;
    }
    result
}

/// Which edges a point in a window of this size would drag. An edge responds
/// within `border` pixels. Near a corner, both of its edges respond.
pub fn edges_at(x: i32, y: i32, width: i32, height: i32, border: i32, corner: i32) -> Edges {
    let on_border = x < border || y < border || x >= width - border || y >= height - border;
    if !on_border {
        return Edges::default();
    }
    let left = x < corner;
    let top = y < corner;
    Edges {
        left,
        top,
        right: !left && x >= width - corner,
        bottom: !top && y >= height - corner,
    }
}

fn snap_down(value: i32, origin: i32, spacing: i32) -> i32 {
    origin + (value - origin).div_euclid(spacing) * spacing
}

fn snap_up(value: i32, origin: i32, spacing: i32) -> i32 {
    snap_down(value + spacing - 1, origin, spacing)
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

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn spacing_scales_with_dpi() {
        assert_eq!(scale(20, 96), 20);
        assert_eq!(scale(20, 144), 30);
        assert_eq!(scale(5, 120), 6);
        assert_eq!(scale(0, 96), 1);
    }

    #[test]
    fn lengths_convert_between_scalings() {
        assert_eq!(rescale(40, 96, 144), 60);
        assert_eq!(rescale(-40, 96, 144), -60);
        assert_eq!(rescale(60, 144, 96), 40);
        assert_eq!(rescale(333, 120, 120), 333);
    }

    #[test]
    fn new_fences_fill_columns_from_the_right() {
        let smallest = MinimumSize {
            width: 200,
            height: 120,
        };
        let spots = free_spots(3, &[], (520, 360), smallest, AREA, 40);
        assert_eq!(
            spots,
            [
                rect(1360, 40, 1880, 400),
                rect(1360, 400, 1880, 760),
                rect(840, 40, 1360, 400)
            ]
        );
        // No room at all: the smallest size, in the corner.
        let full = free_spots(1, &[AREA], (520, 360), smallest, AREA, 40);
        assert_eq!((full[0].right, full[0].top), (1880, 40));
    }

    #[test]
    fn several_new_fences_shrink_until_they_fit() {
        let smallest = MinimumSize {
            width: 200,
            height: 120,
        };
        let taken = [rect(1360, 40, 1880, 400)];
        let place = |count| free_spots(count, &taken, (520, 360), smallest, AREA, 40);
        assert_eq!(place(1), [rect(1360, 400, 1880, 760)]);
        for count in [0, 1, 4, 8, 15, 25] {
            let spots = place(count);
            assert_eq!(spots.len(), count);
            for (index, a) in spots.iter().enumerate() {
                assert!(a.left >= 0 && a.top >= 0 && a.right <= 1920 && a.bottom <= 1032);
                assert!([a.left, a.top, a.right, a.bottom].iter().all(|edge| edge % 40 == 0));
                for b in spots[index + 1..].iter().chain(&taken) {
                    let apart = a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
                    assert!(apart, "{count}: {a:?} {b:?}");
                }
            }
        }
        // Far too many: still one place each, and it does not run forever.
        assert_eq!(place(500).len(), 500);
    }

    #[test]
    fn values_round_to_the_nearest_line() {
        assert_eq!(snap(29, 0, 20), 20);
        assert_eq!(snap(30, 0, 20), 40);
        assert_eq!(snap(-9, 0, 20), 0);
        assert_eq!(snap(-11, 0, 20), -20);
        assert_eq!(snap(57, 48, 20), 48);
    }

    #[test]
    fn moving_keeps_the_size() {
        assert_eq!(snap_move(rect(33, 47, 333, 247), AREA, 20), rect(40, 40, 340, 240));
    }

    #[test]
    fn moving_stays_inside_and_on_the_grid() {
        assert_eq!(snap_move(rect(-500, -500, -200, -300), AREA, 20), rect(0, 0, 300, 200));
        // 1032 - 200 = 832, and the last grid line at or before that is 820.
        assert_eq!(
            snap_move(rect(1900, 1000, 2200, 1200), AREA, 20),
            rect(1620, 820, 1920, 1020)
        );
    }

    const MINIMUM: MinimumSize = MinimumSize { width: 110, height: 50 };

    fn drag(left: bool, top: bool, right: bool, bottom: bool) -> Edges {
        Edges {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn resizing_moves_only_the_dragged_edge() {
        let right = drag(false, false, true, false);
        assert_eq!(
            snap_resize(rect(40, 40, 333, 247), right, AREA, 20, MINIMUM),
            rect(40, 40, 340, 247)
        );
    }

    #[test]
    fn resizing_keeps_the_minimum_size_and_the_grid() {
        let left = drag(true, false, false, false);
        assert_eq!(snap_resize(rect(500, 40, 340, 240), left, AREA, 20, MINIMUM).left, 220);
        let bottom = drag(false, false, false, true);
        assert_eq!(
            snap_resize(rect(40, 40, 340, 10), bottom, AREA, 20, MINIMUM).bottom,
            100
        );
    }

    #[test]
    fn resizing_stops_at_the_last_line_in_the_work_area() {
        let corner = drag(false, false, true, true);
        assert_eq!(
            snap_resize(rect(40, 40, 2500, 2500), corner, AREA, 20, MINIMUM),
            rect(40, 40, 1920, 1020)
        );
    }

    #[test]
    fn edges_land_on_the_grid_at_common_scalings() {
        // A taskbar on the left and top moves the grid's origin.
        let area = rect(48, 30, 1920, 1080);
        for dpi in [96, 120, 144, 192] {
            let spacing = scale(20, dpi);
            let on_grid = |r: Rect| {
                [r.left - 48, r.right - 48, r.top - 30, r.bottom - 30]
                    .iter()
                    .all(|edge| edge % spacing == 0)
            };
            let start = fit(rect(411, 233, 911, 577), area, spacing);
            assert!(on_grid(start), "{dpi}: {start:?}");
            for step in (-900..900).step_by(7) {
                let moved = snap_move(moved_by(start, step, step), area, spacing);
                assert!(on_grid(moved), "{dpi}: {moved:?}");
                assert_eq!((moved.width(), moved.height()), (start.width(), start.height()));
                for edges in [drag(true, true, false, false), drag(false, false, true, true)] {
                    let sized = snap_resize(resized_by(start, edges, step, step), edges, area, spacing, MINIMUM);
                    assert!(on_grid(sized), "{dpi}: {sized:?}");
                    assert!(sized.left >= 48 && sized.top >= 30 && sized.right <= 1920 && sized.bottom <= 1080);
                }
            }
        }
    }

    #[test]
    fn a_spacing_of_one_only_applies_the_limits() {
        assert_eq!(snap_move(rect(33, 47, 333, 247), AREA, 1), rect(33, 47, 333, 247));
        assert_eq!(snap_move(rect(1900, 47, 2200, 247), AREA, 1), rect(1620, 47, 1920, 247));
    }

    #[test]
    fn fitting_shrinks_and_moves_inside() {
        let small = rect(0, 0, 800, 570);
        assert_eq!(fit(rect(1000, 40, 2000, 640), small, 20), rect(0, 0, 800, 560));
    }

    #[test]
    fn borders_and_corners_pick_the_right_edges() {
        let at = |x, y| edges_at(x, y, 400, 300, 5, 16);
        assert_eq!(at(200, 150), Edges::default());
        assert_eq!(at(10, 10), Edges::default()); // Near a corner, but not on the border.
        assert_eq!(at(0, 150), drag(true, false, false, false));
        assert_eq!(at(399, 150), drag(false, false, true, false));
        assert_eq!(at(200, 2), drag(false, true, false, false));
        assert_eq!(at(12, 0), drag(true, true, false, false));
        assert_eq!(at(399, 290), drag(false, false, true, true));
    }
}
