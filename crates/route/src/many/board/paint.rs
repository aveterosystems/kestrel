//! The places near an outline, and the ways between them that pass too near.

use ecad_model::Point;
use ecad_rules::shape::{Core, Outline, Part};

use crate::many::board::grid::{Grid, WAYS, Window};

/// Rounding is no reason to keep further apart.
const ROUNDING: f64 = 1.0;
/// Blocks of so many places a side are looked at together first.
const BLOCK: i32 = 16;

/// The places near an outline.
pub(in crate::many) struct Paint<'a> {
    pub grid: &'a Grid,
    pub outline: &'a Outline,
    pub need: f64,
}

impl Paint<'_> {
    /// Calls `each` with every place on the sheet that is nearer than needed, and with those that only just are not
    /// and their middle, as the way on from them may be.
    pub fn each(&self, mut each: impl FnMut(usize, Option<Point>)) {
        // A slanted step from there can pass at the least distance and end that much further on.
        let most = self.need.hypot(std::f64::consts::SQRT_2 * self.grid.step as f64);
        let window = self.grid.window(self.outline.bounds.grown(most.ceil() as i64));
        let blocks = |from: i32, to: i32| (from..=to).step_by(BLOCK as usize);
        for top in blocks(window.top, window.bottom) {
            for left in blocks(window.left, window.right) {
                let block = Window {
                    left,
                    top,
                    right: (left + BLOCK - 1).min(window.right),
                    bottom: (top + BLOCK - 1).min(window.bottom),
                };
                if self.is_far(block, most) {
                    continue;
                }
                for (n, at) in places(self.grid, block) {
                    match self.distance(Core::Point(at), most) {
                        Some(distance) if distance < self.need - ROUNDING => each(n, None),
                        Some(_) => each(n, Some(at)),
                        None => {}
                    }
                }
            }
        }
    }

    fn is_far(&self, block: Window, most: f64) -> bool {
        let (a, b) = (
            self.grid.point(block.left, block.top),
            self.grid.point(block.right, block.bottom),
        );
        let middle = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        self.distance(Core::Point(middle), most + middle.distance(b) + ROUNDING)
            .is_none()
    }

    fn distance(&self, core: Core, below: f64) -> Option<f64> {
        let part = Part::new(core, 0.0);
        let near = self.outline.parts.iter().filter_map(|own| own.nearest(&part, below));
        near.map(|near| near.distance).min_by(f64::total_cmp)
    }

    /// The ways on from a place to those that are far enough away, without those that come too near on the way.
    pub fn ways_from(&self, at: Point) -> u8 {
        let mut ways = u8::MAX;
        for (n, (dx, dy)) in WAYS.into_iter().enumerate() {
            let to = at + Point::new(i64::from(dx) * self.grid.step, i64::from(dy) * self.grid.step);
            let near = |core| self.distance(core, self.need - ROUNDING).is_some();
            if !near(Core::Point(to)) && near(Core::Line(at, to)) {
                ways &= !(1 << n);
            }
        }
        ways
    }
}

/// The places of a window with their numbers on a sheet.
pub(in crate::many) fn places(grid: &Grid, window: Window) -> impl Iterator<Item = (usize, Point)> + '_ {
    let rows = window.top..=window.bottom;
    rows.flat_map(move |y| (window.left..=window.right).map(move |x| (grid.place(0, x, y) as usize, grid.point(x, y))))
}
