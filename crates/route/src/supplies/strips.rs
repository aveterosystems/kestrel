//! A way as boxes of an even width, so that the area along it has long straight edges.

use super::cells::{Cell, Cells};

/// A box shorter than this, in cells, is no more than a step in the edge.
const SHORT: usize = 6;

/// The room on both sides of a cell of a way, in cells.
type Beside = (i32, i32);

/// The boxes along some ways, `wide` cells across where there is room.
pub(super) fn strips(ways: &[Vec<Cell>], free: &Cells, wide: i32) -> Cells {
    let mut out = Cells::none(free.sheet);
    for way in ways {
        let mut from = 0;
        while from + 1 < way.len() {
            let step = |n: usize| (way[n + 1].0 - way[n].0, way[n + 1].1 - way[n].1);
            let along = step(from);
            let to = (from + 1..way.len() - 1).find(|&n| step(n) != along);
            let to = to.unwrap_or(way.len() - 1);
            Run { free, along, wide }.put(&way[from..=to], &mut out);
            from = to;
        }
        out.put(way.iter().copied());
    }
    out
}

/// A straight part of a way.
struct Run<'a> {
    free: &'a Cells,
    along: Cell,
    wide: i32,
}

impl Run<'_> {
    fn put(&self, cells: &[Cell], out: &mut Cells) {
        let room: Vec<Beside> = cells.iter().map(|&cell| self.beside(cell)).collect();
        let mut from = 0;
        for length in parts(&room, self.wide) {
            let part = from..from + length;
            let left = room[part.clone()].iter().map(|room| room.0).min().unwrap_or(0);
            let right = room[part.clone()].iter().map(|room| room.1).min().unwrap_or(0);
            // Even on both sides, or what one side lacks on the other.
            let half = (self.wide - 1) / 2;
            let to_right = right.min((self.wide - 1 - left).max(self.wide - 1 - half));
            let to_left = left.min(self.wide - 1 - to_right);
            self.put_box(&cells[part], (to_left, to_right), out);
            from += length;
        }
    }

    /// The cells to the left and to the right of one, up to the width that is wanted.
    fn beside(&self, cell: Cell) -> Beside {
        let count = |sign: i32| {
            let is_free = |n: &i32| self.free.has(self.across(cell, sign * n));
            (1..self.wide).take_while(is_free).count() as i32
        };
        (count(-1), count(1))
    }

    fn across(&self, cell: Cell, by: i32) -> Cell {
        (cell.0 + self.along.1 * by, cell.1 + self.along.0 * by)
    }

    /// A box round some cells of the way, and past its ends as far as half its width, which fills the corners.
    fn put_box(&self, cells: &[Cell], (left, right): Beside, out: &mut Cells) {
        let row = |cell: Cell| (-left..=right).map(move |by| self.across(cell, by));
        for &cell in cells {
            out.put(row(cell));
        }
        for (end, sign) in [(cells[0], -1), (cells[cells.len() - 1], 1)] {
            let past =
                (1..=(left + right) / 2).map(|n| (end.0 + sign * n * self.along.0, end.1 + sign * n * self.along.1));
            let is_free = |cell: &Cell| row(*cell).all(|cell| self.free.has(cell));
            past.take_while(is_free).for_each(|cell| out.put(row(cell)));
        }
    }
}

/// How long the boxes of a run are: one for all of it if that is wide enough, or else apart where the room changes.
fn parts(room: &[Beside], wide: i32) -> Vec<usize> {
    let least = |of: &dyn Fn(&Beside) -> i32| room.iter().map(of).min().unwrap_or(0);
    let even = least(&|room| room.0) + least(&|room| room.1) + 1;
    // Three quarters of the width are as good, if that saves a step in the edge.
    let enough = (3 * wide + 3) / 4;
    if even >= enough || room.len() < 2 * SHORT {
        return vec![room.len()];
    }
    let is_tight = |room: &Beside| room.0 + room.1 + 1 < enough;
    let within = SHORT..room.len() - SHORT + 1;
    let changes = |n: &usize| is_tight(&room[n - 1]) != is_tight(&room[*n]);
    let Some(at) = within.clone().find(changes).or_else(|| between(room, within)) else {
        return vec![room.len()];
    };
    let (before, after) = room.split_at(at);
    [parts(before, wide), parts(after, wide)].concat()
}

/// Halfway between the places with least room on the one side and on the other.
fn between(room: &[Beside], within: std::ops::Range<usize>) -> Option<usize> {
    let left = (0..room.len()).min_by_key(|&n| room[n].0)?;
    let right = (0..room.len()).min_by_key(|&n| room[n].1)?;
    let at = (left + right).div_ceil(2);
    (left != right && within.contains(&at)).then_some(at)
}
