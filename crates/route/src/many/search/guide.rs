//! About what is still to pay from each part of the board, worked out on a coarse grid before a search begins.
//!
//! The straight distance says nothing of what is in the way, so on a full board a search that goes by it alone looks
//! nearly everywhere. This sees the walls and the crowds, and leads it round them.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::many::board::grid::{Grid, Place, WAYS, Window};

/// So many places of the grid are one square here, along each side.
pub(in crate::many) const SIDE: i32 = 8;

/// What going through a square costs a step, across and down.
#[derive(Clone, Copy)]
pub(in crate::many) struct Toll {
    pub across: f32,
    pub down: f32,
}

impl Toll {
    fn along(self, way: (i32, i32)) -> f32 {
        match way {
            (_, 0) => self.across,
            (0, _) => self.down,
            _ => self.across + self.down,
        }
    }
}

/// The squares of a window, layer by layer.
pub(in crate::many) struct CoarseGrid<'a> {
    grid: &'a Grid,
    window: Window,
    width: i32,
    height: i32,
}

impl<'a> CoarseGrid<'a> {
    pub fn new(grid: &'a Grid, window: Window) -> Self {
        Self {
            grid,
            window,
            width: (window.right - window.left) / SIDE + 1,
            height: (window.bottom - window.top) / SIDE + 1,
        }
    }

    fn sheet(&self) -> usize {
        (self.width * self.height) as usize
    }

    fn at(&self, layer: usize, x: i32, y: i32) -> usize {
        layer * self.sheet() + (y * self.width + x) as usize
    }

    fn split(&self, square: usize) -> (usize, i32, i32) {
        let on_sheet = (square % self.sheet()) as i32;
        (square / self.sheet(), on_sheet % self.width, on_sheet / self.width)
    }

    /// The square of a place, if it is in the window.
    fn of(&self, place: Place) -> Option<usize> {
        let (layer, x, y) = self.grid.split(place);
        let window = &self.window;
        let is_in = window.has(x, y);
        is_in.then(|| self.at(layer, (x - window.left) / SIDE, (y - window.top) / SIDE))
    }

    /// The places of a square on its layer.
    fn places(&self, square: usize) -> (usize, Window) {
        let (layer, x, y) = self.split(square);
        let (left, top) = (self.window.left + x * SIDE, self.window.top + y * SIDE);
        let places = Window {
            left,
            top,
            right: (left + SIDE - 1).min(self.window.right),
            bottom: (top + SIDE - 1).min(self.window.bottom),
        };
        (layer, places)
    }

    fn beside(&self, square: usize, (dx, dy): (i32, i32)) -> Option<usize> {
        let (layer, x, y) = self.split(square);
        let (x, y) = (x + dx, y + dy);
        let is_in = (0..self.width).contains(&x) && (0..self.height).contains(&y);
        is_in.then(|| self.at(layer, x, y))
    }
}

pub(in crate::many) struct Guide<'a> {
    squares: CoarseGrid<'a>,
    /// What is still to pay from each square.
    left: Vec<f32>,
    /// The least that it is from those that weren't come to.
    most: f32,
    /// How many squares were looked at.
    pub work: u64,
}

impl<'a> Guide<'a> {
    /// Goes back from the goals until it comes to where the search starts. `toll`, and `via` for what a via in a square
    /// costs, are only asked where it comes to.
    pub fn new(
        squares: CoarseGrid<'a>,
        from: &[Place],
        to: &[Place],
        toll: impl Fn(usize, Window) -> Toll,
        via: impl Fn(Window) -> f32,
    ) -> Self {
        let (sheet, all) = (squares.sheet(), squares.sheet() * squares.grid.layers.len());
        let mut tolls: Vec<Option<Toll>> = vec![None; all];
        let mut toll_of = |square: usize| {
            *tolls[square].get_or_insert_with(|| {
                let (layer, places) = squares.places(square);
                toll(layer, places)
            })
        };
        // A via goes through all layers, so it costs the same on each.
        let mut vias: Vec<Option<f32>> = vec![None; sheet];
        let mut is_start = vec![false; all];
        let starts = from.iter().filter_map(|&place| squares.of(place));
        starts.for_each(|square| is_start[square] = true);
        let mut open = Open::new(all);
        let goals = to.iter().filter_map(|&place| squares.of(place));
        goals.for_each(|square| open.reach(square, 0.0));
        let (mut most, mut work) = (f32::MAX, 0);
        while let Some(square) = open.next() {
            let left = open.left[square];
            if is_start[square] {
                most = left;
                break;
            }
            work += 1;
            let here = toll_of(square);
            for way in WAYS {
                if let Some(to) = squares.beside(square, way) {
                    let step = (here.along(way) + toll_of(to).along(way)) / 2.0;
                    open.reach(to, left + SIDE as f32 * step);
                }
            }
            let spot = square % sheet;
            let via = *vias[spot].get_or_insert_with(|| via(squares.places(spot).1));
            if via < f32::MAX {
                let others = (spot..all).step_by(sheet).filter(|&other| other != square);
                others.for_each(|other| open.reach(other, left + via));
            }
        }
        Self {
            squares,
            left: open.left,
            most,
            work,
        }
    }

    /// About what is still to pay from a place, by the four squares whose middles are round it.
    pub fn left(&self, (layer, x, y): (usize, i32, i32)) -> f32 {
        let squares = &self.squares;
        let (last_x, last_y) = (squares.width - 1, squares.height - 1);
        let along = |at: i32, first: i32, last: i32| {
            let at = ((at - first) as f32 + 0.5) / SIDE as f32 - 0.5;
            at.clamp(0.0, last as f32)
        };
        let (x, y) = (
            along(x, squares.window.left, last_x),
            along(y, squares.window.top, last_y),
        );
        let (left, top) = (x as i32, y as i32);
        let (across, down) = (x - left as f32, y - top as f32);
        let at = |x: i32, y: i32| self.left[squares.at(layer, x.min(last_x), y.min(last_y))].min(self.most);
        let row = |y: i32| at(left, y) * (1.0 - across) + at(left + 1, y) * across;
        row(top) * (1.0 - down) + row(top + 1) * down
    }
}

/// The squares that were come to, the cheapest first.
struct Open {
    left: Vec<f32>,
    queue: BinaryHeap<Reverse<(u64, usize)>>,
}

impl Open {
    fn new(squares: usize) -> Self {
        Self {
            left: vec![f32::MAX; squares],
            queue: BinaryHeap::new(),
        }
    }

    fn reach(&mut self, square: usize, cost: f32) {
        if cost < self.left[square] {
            self.left[square] = cost;
            self.queue.push(Reverse((rank(cost), square)));
        }
    }

    fn next(&mut self) -> Option<usize> {
        loop {
            let Reverse((cost, square)) = self.queue.pop()?;
            // It was come to for less since it was put there.
            if cost <= rank(self.left[square]) {
                return Some(square);
            }
        }
    }
}

/// Eighths of a step tell costs apart well enough.
fn rank(cost: f32) -> u64 {
    (cost * 8.0) as u64
}

#[cfg(test)]
mod tests {
    use ecad_model::{LayerId, Point, Rect, mm};

    use super::*;

    /// Two layers of 20 by 20 mm. A wall across the first leaves a gap at one end, and vias cost what is asked.
    fn guide(grid: &Grid, via: f32) -> Guide<'_> {
        let toll = |layer: usize, square: Window| {
            let is_wall = layer == 0 && square.has(square.left, 200) && square.left < 320;
            let step = if is_wall { 1000.0 } else { 1.0 };
            let (across, down) = (step, step);
            Toll { across, down }
        };
        let (from, to) = (grid.place(0, 20, 100), grid.place(0, 20, 300));
        Guide::new(CoarseGrid::new(grid, grid.all()), &[from], &[to], toll, |_| via)
    }

    fn grid() -> Grid {
        let bounds = Rect::around([Point::default(), Point::new(mm(20.0), mm(20.0))]);
        Grid::new(bounds, 0, &Default::default(), vec![LayerId(0), LayerId(31)])
    }

    #[test]
    fn it_leads_round_a_wall_or_beneath_it_whichever_is_cheaper() {
        let grid = grid();
        // Straight on it is 200 steps. Round the wall it is 300 across and 100 down, and the same
        // back.
        let round = guide(&grid, f32::MAX).left((0, 20, 100));
        assert!((780.0..850.0).contains(&round), "{round}");
        let beneath = guide(&grid, 20.0).left((0, 20, 100));
        assert!((220.0..260.0).contains(&beneath), "{beneath}");
    }

    #[test]
    fn it_changes_evenly_from_place_to_place() {
        let grid = grid();
        let guide = guide(&grid, 20.0);
        let along: Vec<f32> = (230..290).map(|y| guide.left((0, 20, y))).collect();
        for pair in along.windows(2) {
            assert!((pair[0] - pair[1] - 1.0).abs() < 0.01, "{pair:?}");
        }
    }
}
