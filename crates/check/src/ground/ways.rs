//! The shortest way through the ground from one place to another, on any layer that vias join.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use ecad_model::{LayerId, Nm, Point};

use super::copper::Copper;

/// A square of a layer of [`Copper::layers`].
pub(super) type Place = (usize, usize);

/// A way through the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Its corners, from one end to the other.
    pub points: Vec<Point>,
    /// How long it is along the layers.
    pub along: Nm,
    /// How long it is through the board, in vias.
    pub through: Nm,
}

impl Way {
    /// Its whole length.
    pub fn length(&self) -> Nm {
        self.along + self.through
    }
}

/// How far round the straight line a way is looked for at first.
const NEAR: usize = 20;

/// The shortest way between two places. `None` if no ground joins them, or only by ways much longer than `most`.
/// `apart` is how far it is from one copper layer to the next.
pub(super) fn shortest(copper: &Copper, from: Place, to: Place, apart: Nm, most: Nm) -> Option<Way> {
    let piece = copper.piece(from.0, from.1)?;
    if copper.piece(to.0, to.1)? != piece {
        return None;
    }
    let grid = &copper.grid;
    let across = (from.1 % grid.columns).abs_diff(to.1 % grid.columns) as f64;
    let down = (from.1 / grid.columns).abs_diff(to.1 / grid.columns) as f64;
    // Before it is pulled straight a way is up to 8 % longer.
    let most = most as f64 / grid.step as f64 * 1.09 + 2.0;
    let mut room = NEAR + across.max(down) as usize / 4;
    loop {
        let window = Window::round(copper, from.1, to.1, room);
        // A way that leaves the window goes past its edge and back, so a shorter one than that is the shortest.
        let out = 2.0 * room as f64;
        let outside = f64::min((across + out).hypot(down), across.hypot(down + out));
        let is_all = window.columns == grid.columns && window.rows == grid.rows;
        let found = window.search(copper, from, to, apart as f64 / grid.step as f64, most);
        room = match found {
            Some((cost, places)) if is_all || cost <= outside => return Some(way(copper, &places, apart)),
            // No shorter way than this one leaves a window with this much room.
            Some((cost, _)) => (room + 1).max(cost as usize / 2 + 1),
            None if is_all || outside > most => return None,
            None => room * 3,
        };
    }
}

/// A part of the grid that a search keeps to.
struct Window {
    left: usize,
    top: usize,
    columns: usize,
    rows: usize,
}

/// The eight ways on from a square, and how long each is.
const STEPS: [(isize, isize, f32); 8] = {
    const S: f32 = std::f32::consts::SQRT_2;
    [
        (1, 0, 1.0),
        (-1, 0, 1.0),
        (0, 1, 1.0),
        (0, -1, 1.0),
        (1, 1, S),
        (1, -1, S),
        (-1, 1, S),
        (-1, -1, S),
    ]
};

/// The length at the start of a search, as zero is taken.
const START: f32 = 1.0;
/// Of ways that are equally long, this has the search try those first that are nearly there. It makes a way at most
/// this much too long.
const TOWARDS: f32 = 1.002;

impl Window {
    fn round(copper: &Copper, a: usize, b: usize, room: usize) -> Self {
        let grid = &copper.grid;
        let span = |a: usize, b: usize, most: usize| {
            let from = a.min(b).saturating_sub(room);
            (from, (a.max(b) + room + 1).min(most) - from)
        };
        let (left, columns) = span(a % grid.columns, b % grid.columns, grid.columns);
        let (top, rows) = span(a / grid.columns, b / grid.columns, grid.rows);
        Self {
            left,
            top,
            columns,
            rows,
        }
    }

    /// The number of a place in this window.
    fn node(&self, (layer, square): Place, columns: usize) -> usize {
        let (column, row) = (square % columns - self.left, square / columns - self.top);
        (layer * self.rows + row) * self.columns + column
    }

    fn place(&self, node: usize, columns: usize) -> Place {
        let (line, column) = (node / self.columns, node % self.columns);
        let row = line % self.rows + self.top;
        (line / self.rows, row * columns + column + self.left)
    }

    /// The places on the shortest way within the window, and how many squares long it is, if that is no more than
    /// `most`. This is A*, by the length of the way with nothing in it.
    fn search(&self, copper: &Copper, from: Place, to: Place, apart: f64, most: f64) -> Option<(f64, Vec<Place>)> {
        let columns = copper.grid.columns;
        let size = self.columns * self.rows * copper.layers.len();
        // Zero stands for not reached: memory of zeros costs nothing where the search doesn't get to.
        let mut lengths = vec![0.0f32; size];
        let mut came = vec![0u32; size];
        let (start, end) = (self.node(from, columns), self.node(to, columns));
        let (to_column, to_row) = (end % self.columns, end / self.columns % self.rows);
        let left = |column: usize, row: usize| {
            let (x, y) = (column.abs_diff(to_column) as f32, row.abs_diff(to_row) as f32);
            TOWARDS * (x.max(y) + (std::f32::consts::SQRT_2 - 1.0) * x.min(y))
        };
        let mut open = BinaryHeap::new();
        lengths[start] = START;
        open.push(Reverse((Cost(START), start)));
        while let Some(Reverse((Cost(cost), node))) = open.pop() {
            if f64::from(cost - START) > most * f64::from(TOWARDS) {
                return None;
            }
            if node == end {
                return Some((f64::from(lengths[end] - START), self.back(&came, end, columns)));
            }
            let length = lengths[node];
            let (layer, square) = self.place(node, columns);
            let (column, row) = (node % self.columns, node / self.columns % self.rows);
            if cost > length + left(column, row) + 0.01 {
                continue;
            }
            let mut go = |next: usize, longer: f32, left: f32| {
                if lengths[next] == 0.0 || longer + 1e-3 < lengths[next] {
                    lengths[next] = longer;
                    came[next] = node as u32 + 1;
                    open.push(Reverse((Cost(longer + left), next)));
                }
            };
            for (x, y, step) in STEPS {
                let (Some(c), Some(r)) = (column.checked_add_signed(x), row.checked_add_signed(y)) else {
                    continue;
                };
                let next = (layer * self.rows + r) * self.columns + c;
                let there = (r + self.top) * columns + c + self.left;
                if c < self.columns && r < self.rows && copper.ground[layer][there] {
                    go(next, length + step, left(c, r));
                }
            }
            if copper.has_join(square) {
                for LayerId(other) in copper.joins[&square].iter() {
                    let deep = layer.abs_diff(other as usize) as f64 * apart;
                    let next = self.node((other as usize, square), columns);
                    go(next, length + deep as f32, left(column, row));
                }
            }
        }
        None
    }

    fn back(&self, came: &[u32], end: usize, columns: usize) -> Vec<Place> {
        let mut out = vec![self.place(end, columns)];
        let mut at = end;
        while came[at] != 0 {
            at = came[at] as usize - 1;
            out.push(self.place(at, columns));
        }
        out.reverse();
        out
    }
}

/// So that a heap can hold it. It is never NaN.
#[derive(Clone, Copy, PartialEq)]
struct Cost(f32);

impl Eq for Cost {}

impl PartialOrd for Cost {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Cost {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The way over some places, pulled straight. Steps from square to square go in eight directions only, which makes a
/// way up to 8 % too long.
fn way(copper: &Copper, places: &[Place], apart: Nm) -> Way {
    let grid = &copper.grid;
    let mut out = Way {
        points: vec![],
        along: 0,
        through: 0,
    };
    for on_layer in places.chunk_by(|a, b| a.0 == b.0) {
        let squares: Vec<usize> = on_layer.iter().map(|place| place.1).collect();
        // Once from each end, as pulling from one leaves a little slack at the far side of each corner.
        let mut squares = pulled(copper, on_layer[0].0, &squares);
        squares.reverse();
        let mut squares = pulled(copper, on_layer[0].0, &squares);
        squares.reverse();
        let points: Vec<Point> = squares.iter().map(|&square| grid.middle(square)).collect();
        out.along += points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() as Nm;
        out.points.extend(points);
    }
    let deep: usize = places.windows(2).map(|w| w[0].0.abs_diff(w[1].0)).sum();
    out.through = deep as Nm * apart;
    out.points.dedup();
    out
}

/// Only the corners that are needed to stay on the ground.
fn pulled(copper: &Copper, layer: usize, squares: &[usize]) -> Vec<usize> {
    let Some((&first, &last)) = squares.first().zip(squares.last()) else {
        return vec![];
    };
    let every: Vec<usize> = squares
        .windows(2)
        .flat_map(|w| between(copper, w[0], w[1]))
        .chain([last])
        .collect();
    let mut out = vec![first];
    let mut from = first;
    let mut before = first;
    for &square in &every {
        if !is_open(copper, layer, from, square) {
            out.push(before);
            from = before;
        }
        before = square;
    }
    out.push(last);
    out.dedup();
    out
}

/// The squares on a straight line, without the last.
fn between(copper: &Copper, a: usize, b: usize) -> impl Iterator<Item = usize> {
    let columns = copper.grid.columns;
    let split = move |square: usize| ((square % columns) as f64, (square / columns) as f64);
    let ((ax, ay), (bx, by)) = (split(a), split(b));
    let count = (bx - ax).abs().max((by - ay).abs()) as usize;
    (0..count).map(move |n| {
        let share = n as f64 / count as f64;
        let (x, y) = (ax + (bx - ax) * share, ay + (by - ay) * share);
        y.round() as usize * columns + x.round() as usize
    })
}

/// Whether there is ground all along the straight line between two squares of a layer.
pub(super) fn is_open(copper: &Copper, layer: usize, a: usize, b: usize) -> bool {
    between(copper, a, b).all(|square| copper.ground[layer][square])
}
