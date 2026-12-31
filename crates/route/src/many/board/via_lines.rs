//! The lines that the vias in front of a chip stand on. Its pins lead out side by side, and those that go down do so
//! through vias in one row, or two where one has not enough room, far enough off that another track passes between them
//! and the pads. Each via where there happened to be room shuts in the pins beside its own.

use ecad_model::{Board, Footprint, Nm, Rect};
use ecad_rules::shape;

use crate::many::board::grid::{Grid, Place};

/// So many pads in line are a side of a chip.
const IN_LINE: usize = 6;
/// Pads further apart than this have room for vias between them.
const PITCH: Nm = 800_000;
/// Ends of pads this close to each other are in line.
const SAME: Nm = 50_000;
/// Between the ends of the pads and the first row: a track of 0.2 mm with 0.15 mm on both sides.
const ROOM: Nm = 500_000;
/// How many times more a via costs in front of the pins and not in a row.
const BESIDE: f32 = 2.0;

/// By spot, whether it is in front of the pins of a chip and on none of the lines. Empty when there is no such chip.
#[derive(Debug, Default)]
pub(in crate::many) struct ViaLines(Vec<bool>);

impl ViaLines {
    /// For vias of a size, and rows of them so many steps apart.
    pub fn new(board: &Board, grid: &Grid, size: Nm, apart: i32) -> Self {
        let first = ((size / 2 + ROOM) as f64 / grid.step as f64).round() as i32;
        let rows: Vec<Row> = board.footprints.iter().flat_map(|part| rows(part)).collect();
        if rows.is_empty() {
            return Self::default();
        }
        let mut beside = vec![false; grid.sheet()];
        // The lines last, as those of two sides cross in front of a corner.
        for is_line in [false, true] {
            for row in &rows {
                for off in (0..first + apart).filter(|&off| (off == first) == is_line) {
                    for spot in row.along(grid, off, first + apart) {
                        beside[spot as usize] = !is_line;
                    }
                }
            }
        }
        Self(beside)
    }

    /// How many times more a via costs at a spot.
    pub fn times(&self, spot: Place) -> f32 {
        if self.0.get(spot as usize) == Some(&true) {
            BESIDE
        } else {
            1.0
        }
    }
}

/// Close pads along one side of a part.
struct Row {
    pads: Rect,
    /// The way out of them.
    out: (i32, i32),
}

impl Row {
    /// The spots so far off the ends of the pads, the whole length of the row and as much further on both sides.
    fn along<'a>(&self, grid: &'a Grid, off: i32, further: i32) -> impl Iterator<Item = Place> + use<'a> {
        let pads = grid.window(self.pads);
        let across = |way: i32, low: i32, high: i32| match way {
            0 => (low - further, high + further),
            1 => (high + off, high + off),
            _ => (low - off, low - off),
        };
        let (left, right) = across(self.out.0, pads.left, pads.right);
        let (top, bottom) = across(self.out.1, pads.top, pads.bottom);
        let spots = (top..=bottom).flat_map(move |y| (left..=right).map(move |x| (x, y)));
        spots
            .filter(|&(x, y)| grid.holds(x, y))
            .map(|(x, y)| grid.place(0, x, y))
    }
}

fn rows(part: &Footprint) -> Vec<Row> {
    let pads = part.pads.iter().filter(|pad| pad.drill.is_none());
    let round = |parts: Vec<shape::Part>| parts.iter().fold(Rect::EMPTY, |all, one| all.union(one.bounds()));
    let pads: Vec<Rect> = pads.map(|pad| round(shape::pad(pad, &part.place, 0))).collect();
    let all = pads.iter().fold(Rect::EMPTY, |all, pad| all.union(*pad));
    let row = |(dx, dy): (i32, i32)| {
        // How far out a pad reaches on that side.
        let end = |r: &Rect| match (dx, dy) {
            (1, _) => r.max.x,
            (-1, _) => -r.min.x,
            (_, 1) => r.max.y,
            _ => -r.min.y,
        };
        let own: Vec<&Rect> = pads.iter().filter(|pad| end(&all) - end(pad) <= SAME).collect();
        if own.len() < IN_LINE {
            return None;
        }
        let round = own.iter().fold(Rect::EMPTY, |all, pad| all.union(**pad));
        let long = if dx == 0 {
            round.max.x - round.min.x
        } else {
            round.max.y - round.min.y
        };
        (long <= PITCH * own.len() as Nm).then_some(Row {
            pads: round,
            out: (dx, dy),
        })
    };
    [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().filter_map(row).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{LayerId, mm};

    use super::*;
    use crate::sketch;

    #[test]
    fn vias_in_front_of_close_pins_stand_on_two_lines() {
        let row = |x: f64, nets: u32| (0..nets).map(move |n| sketch::pad(n + 1, (x, 5.0 + 0.5 * f64::from(n))));
        let mut board = sketch::board(2, 20);
        let chip = sketch::part((0.0, 0.0), row(10.0, 8).chain(row(5.0, 8)).collect());
        board.footprints = Arc::new(vec![Arc::new(chip)]);
        let bounds = Rect::around([sketch::at((0.0, 0.0)), sketch::at((20.0, 20.0))]);
        let grid = Grid::new(bounds, 0, &Default::default(), vec![LayerId(0), LayerId(1)]);
        let lines = ViaLines::new(&board, &grid, mm(0.6), 15);
        let edge = shape::pad(&board.footprints[0].pads[0], &board.footprints[0].place, 0)[0]
            .bounds()
            .max
            .x;
        let steps = |from: Nm| ((from - grid.point(0, 0).x) as f64 / grid.step as f64).round() as i32;
        let (row, middle) = (steps(mm(7.0)), steps(edge));
        let times = |off: i32| lines.times(grid.place(0, middle + off, row));
        // The first line is 0.3 + 0.5 mm off, and the second 15 steps of 0.05 mm further.
        assert_eq!(
            [times(3), times(15), times(16), times(17), times(30)],
            [BESIDE, BESIDE, 1.0, BESIDE, BESIDE]
        );
        assert_eq!((times(31), times(40)), (1.0, 1.0));
        assert_eq!(
            lines.times(grid.place(0, middle + 3, steps(mm(14.0)))),
            1.0,
            "not in front of a pin"
        );
        // Pads with room between them need no row.
        let mut board = sketch::board(2, 20);
        let wide = (0..8).map(|n| sketch::pad(n + 1, (10.0, 2.0 * f64::from(n)))).collect();
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), wide))]);
        assert!(ViaLines::new(&board, &grid, mm(0.6), 15).0.is_empty());
    }
}
