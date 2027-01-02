//! The board as places on a grid, layer by layer.

use ecad_model::{Board, LayerId, Nm, Point, Rect};

/// How far neighbouring places are apart where tracks are thin and close.
const STEP: Nm = 50_000;
/// The same at most, where they are wide and far apart.
const WIDEST_STEP: Nm = 200_000;
/// More places than this take too much memory at the usual step.
const MOST_PLACES: i64 = 60_000_000;

/// The eight ways on from a place, the straight ones first.
pub(in crate::many) const WAYS: [(i32, i32); 8] =
    [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

/// A place on a layer: the layers one after the other, each row by row.
pub(in crate::many) type Place = u32;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::many) struct Grid {
    pub step: Nm,
    origin: Point,
    pub width: i32,
    pub height: i32,
    /// The layers that tracks may be laid on, from the top.
    pub layers: Vec<LayerId>,
}

impl Grid {
    /// Covers `bounds` in steps of `finest` or less, so that places lie on as many as can be of the columns (`x`) and
    /// rows (`y`) that are asked for.
    pub fn new(bounds: Rect, finest: Nm, [x, y]: &[Vec<Nm>; 2], layers: Vec<LayerId>) -> Self {
        let mut step = STEP;
        while 2 * step <= finest.min(WIDEST_STEP) {
            step *= 2;
        }
        let count = |step: Nm| {
            let across = |least: Nm, most: Nm| (most - least) / step + 3;
            across(bounds.min.x, bounds.max.x) * across(bounds.min.y, bounds.max.y) * layers.len() as i64
        };
        while count(step) > MOST_PLACES {
            step *= 2;
        }
        let (x, y) = (usual_rest(x, step), usual_rest(y, step));
        let start = |least: Nm, rest: Nm| (least - rest).div_euclid(step) * step + rest;
        let origin = Point::new(start(bounds.min.x, x), start(bounds.min.y, y));
        let cells = |from: Nm, to: Nm| ((to - from) / step + 2) as i32;
        Self {
            step,
            width: cells(origin.x, bounds.max.x),
            height: cells(origin.y, bounds.max.y),
            origin,
            layers,
        }
    }

    /// How many places one layer has.
    pub fn sheet(&self) -> usize {
        self.width as usize * self.height as usize
    }

    pub fn len(&self) -> usize {
        self.sheet() * self.layers.len()
    }

    pub fn place(&self, layer: usize, x: i32, y: i32) -> Place {
        (layer * self.sheet() + y as usize * self.width as usize + x as usize) as Place
    }

    /// The layer, column and row of a place.
    pub fn split(&self, place: Place) -> (usize, i32, i32) {
        let (layer, on_sheet) = (place as usize / self.sheet(), place as usize % self.sheet());
        let width = self.width as usize;
        (layer, (on_sheet % width) as i32, (on_sheet / width) as i32)
    }

    pub fn point(&self, x: i32, y: i32) -> Point {
        self.origin + Point::new(Nm::from(x) * self.step, Nm::from(y) * self.step)
    }

    pub fn point_of(&self, place: Place) -> Point {
        let (_, x, y) = self.split(place);
        self.point(x, y)
    }

    pub fn holds(&self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    /// The columns and rows that a box covers.
    pub fn window(&self, bounds: Rect) -> Window {
        let first =
            |at: Nm, origin: Nm, most: i32| ((at - origin).div_euclid(self.step) + 1).clamp(0, most.into()) as i32;
        let last =
            |at: Nm, origin: Nm, most: i32| (at - origin).div_euclid(self.step).clamp(-1, Nm::from(most) - 1) as i32;
        Window {
            left: first(bounds.min.x - 1, self.origin.x, self.width),
            top: first(bounds.min.y - 1, self.origin.y, self.height),
            right: last(bounds.max.x, self.origin.x, self.width),
            bottom: last(bounds.max.y, self.origin.y, self.height),
        }
    }

    pub fn all(&self) -> Window {
        Window {
            left: 0,
            top: 0,
            right: self.width - 1,
            bottom: self.height - 1,
        }
    }

    /// The least window round some places.
    pub fn round(&self, places: impl IntoIterator<Item = Place>) -> Window {
        let start = Window {
            left: i32::MAX,
            top: i32::MAX,
            right: i32::MIN,
            bottom: i32::MIN,
        };
        places.into_iter().fold(start, |all, place| {
            let (_, x, y) = self.split(place);
            Window {
                left: all.left.min(x),
                top: all.top.min(y),
                right: all.right.max(x),
                bottom: all.bottom.max(y),
            }
        })
    }
}

/// Columns and rows, the last ones included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::many) struct Window {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Window {
    pub fn grown(self, by: i32, grid: &Grid) -> Self {
        Self {
            left: (self.left - by).max(0),
            top: (self.top - by).max(0),
            right: (self.right + by).min(grid.width - 1),
            bottom: (self.bottom + by).min(grid.height - 1),
        }
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }

    /// Whether two have any place in common.
    pub fn meets(&self, other: Self) -> bool {
        self.left <= other.right && other.left <= self.right && self.top <= other.bottom && other.top <= self.bottom
    }

    /// How far another is from this one, along the axis where that is more, and its place nearest to the middle of this.
    pub fn nearest_in(&self, other: Self) -> (i32, Self) {
        let gap = |least: i32, most: i32, from: i32, to: i32| (from - most).max(least - to).max(0);
        let away = gap(self.left, self.right, other.left, other.right).max(gap(
            self.top,
            self.bottom,
            other.top,
            other.bottom,
        ));
        let x = ((self.left + self.right) / 2).clamp(other.left, other.right);
        let y = ((self.top + self.bottom) / 2).clamp(other.top, other.bottom);
        let at = Self {
            left: x,
            top: y,
            right: x,
            bottom: y,
        };
        (away, at)
    }

    pub fn size(&self) -> i64 {
        i64::from(self.right - self.left + 1) * i64::from(self.bottom - self.top + 1)
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// What most lengths leave when they are divided by the step.
fn usual_rest(lengths: &[Nm], step: Nm) -> Nm {
    let mut counts = std::collections::BTreeMap::new();
    for length in lengths {
        *counts.entry(length.rem_euclid(step)).or_insert(0_usize) += 1;
    }
    // Of equals the least, so that the answer does not hang on the order.
    let most = counts
        .iter()
        .max_by_key(|&(rest, count)| (*count, std::cmp::Reverse(*rest)));
    most.map_or(0, |(&rest, _)| rest)
}

/// The board's outline, or a box round everything on it when it has none.
pub(in crate::many) fn bounds(board: &Board, edge: Option<Rect>) -> Rect {
    edge.unwrap_or_else(|| {
        let pads = board
            .footprints
            .iter()
            .flat_map(|f| f.pads.iter().map(|p| ecad_rules::shape::pad_centre(p, &f.place)));
        Rect::around(pads).grown(5_000_000)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        let pads = [vec![1_020_000, 2_020_000], vec![510_000, 760_000]];
        Grid::new(
            Rect::around([Point::new(0, 0), Point::new(3_000_000, 1_000_000)]),
            STEP,
            &pads,
            vec![LayerId(0), LayerId(3)],
        )
    }

    #[test]
    fn pads_are_in_the_middle_of_places() {
        let grid = grid();
        let window = grid.window(Rect::around([Point::new(1_020_000, 510_000)]));
        assert_eq!((window.left, window.top), (window.right, window.bottom));
        assert_eq!(grid.point(window.left, window.top), Point::new(1_020_000, 510_000));
    }

    #[test]
    fn a_place_is_split_and_put_together_again() {
        let grid = grid();
        assert_eq!(grid.split(grid.place(1, 7, 3)), (1, 7, 3));
        assert_eq!(grid.len(), 2 * grid.sheet());
    }

    #[test]
    fn another_window_is_as_far_as_its_nearest_side() {
        let window = |left, top, right, bottom| Window {
            left,
            top,
            right,
            bottom,
        };
        let here = window(10, 10, 20, 20);
        assert_eq!(here.nearest_in(window(25, 0, 60, 90)), (5, window(25, 15, 25, 15)));
        assert_eq!(here.nearest_in(window(0, 0, 3, 2)), (8, window(3, 2, 3, 2)));
        assert_eq!(here.nearest_in(window(0, 0, 50, 50)).0, 0);
    }

    #[test]
    fn a_window_holds_what_is_in_the_box_and_nothing_else() {
        let grid = grid();
        let bounds = Rect::around([Point::new(100_000, 100_000), Point::new(400_000, 300_000)]);
        let window = grid.window(bounds);
        for y in 0..grid.height {
            for x in 0..grid.width {
                assert_eq!(window.has(x, y), bounds.contains(grid.point(x, y)), "{x} {y}");
            }
        }
    }

    #[test]
    fn a_large_board_gets_a_wider_step() {
        let large = Rect::around([Point::new(0, 0), Point::mm(400.0, 400.0)]);
        let layers = vec![LayerId(0), LayerId(1), LayerId(2)];
        assert!(Grid::new(large, STEP, &Default::default(), layers).step > STEP);
    }

    #[test]
    fn wide_tracks_get_a_wider_step() {
        let bounds = Rect::around([Point::new(0, 0), Point::mm(10.0, 10.0)]);
        let step = |finest| Grid::new(bounds, finest, &Default::default(), vec![LayerId(0)]).step;
        assert_eq!(
            [50_000, 99_999, 100_000, 5_000_000].map(step),
            [STEP, STEP, 2 * STEP, WIDEST_STEP]
        );
    }
}
