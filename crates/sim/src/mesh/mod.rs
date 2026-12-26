//! A mesh of squares that fits itself to the copper.
//!
//! Each square holds the exact share of copper inside it, so a straight track is solved exactly at
//! any angle and any square size (the finite cell method: Parvizian, Düster and Rank, 2007).
//! Squares split until each holds at most one edge of copper, then wherever the error is largest.
//! Two pieces of copper in one square are kept apart, so a gap never carries current.
//!
//! - `key`, `square` and `clip` say where a square is, how large, and what copper it holds.
//! - `moments` sums over the copper in a square. `pieces` tells apart what does not touch inside it.
//! - `splitting` makes the squares, `building` puts a sheet together from them, and `corners` joins
//!   the values at their corners.
//! - `lookup` finds squares by place. `error` says how good an answer is and where to split.

mod building;
mod clip;
mod corners;
mod error;
mod key;
mod lookup;
mod moments;
mod pieces;
mod splitting;
mod square;
#[cfg(test)]
mod tests;

pub(crate) use clip::Clip;
pub(crate) use error::{CAUTION, worst_squares};
pub(crate) use key::Key;
pub(crate) use moments::{Moments, quadrature_or_full, stiffness};
pub(crate) use splitting::{Hint, Sizes};
pub(crate) use square::{Square, corner_weights, slope};

/// A place on the board in nanometres, or inside a square in units of its side.
pub(crate) type Xy = [f64; 2];

/// One piece of copper in one square.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub key: Key,
    pub moments: Moments,
    /// The corners' places in [`Sheet::ties`].
    pub nodes: [u32; 4],
    /// Its outline, when copper does not fill the square.
    pub clip: Option<Box<Clip>>,
}

impl Cell {
    /// Whether a place, in units of the square, is on this piece of copper.
    pub(crate) fn holds(&self, square: Square, [x, y]: Xy) -> bool {
        let p = [square.min[0] + x * square.side, square.min[1] + y * square.side];
        self.clip.as_ref().is_none_or(|c| c.contains(p))
    }
}

/// The mesh of one net on one layer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    root: Option<Square>,
    /// In the order of [`Key::code`]. Two pieces in the same square sit next to each other.
    pub cells: Vec<Cell>,
    codes: Vec<u64>,
    /// How many free values it has.
    pub free: usize,
    /// For each corner, where its span of `parts` starts.
    starts: Vec<u32>,
    /// The free values a corner follows and by how much. Most follow one, wholly.
    parts: Vec<(u32, f64)>,
}

impl Sheet {
    pub(crate) fn nodes(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// The free values a corner follows, and by how much.
    pub(crate) fn ties(&self, node: u32) -> &[(u32, f64)] {
        &self.parts[self.starts[node as usize] as usize..self.starts[node as usize + 1] as usize]
    }

    /// Hands a square's matrix on to the free values its corners follow.
    pub(crate) fn scatter(&self, nodes: &[u32; 4], k: &[[f64; 4]; 4], mut put: impl FnMut(u32, u32, f64)) {
        for (&a, row) in nodes.iter().zip(k) {
            for (&b, v) in nodes.iter().zip(row) {
                for &(i, wa) in self.ties(a) {
                    self.ties(b).iter().for_each(|&(j, wb)| put(i, j, v * wa * wb));
                }
            }
        }
    }

    /// Corner values from free values.
    pub(crate) fn spread_out(&self, free: &[f64]) -> Vec<f64> {
        let one = |i| self.ties(i as u32).iter().map(|&(j, w)| w * free[j as usize]).sum();
        (0..self.nodes()).map(one).collect()
    }

    /// Where each free value lies.
    pub(crate) fn places(&self) -> Vec<Xy> {
        let mut places = vec![[0.0; 2]; self.free];
        for c in &self.cells {
            let square = self.square(c);
            for (k, &n) in c.nodes.iter().enumerate() {
                if let [(i, _)] = self.ties(n) {
                    places[*i as usize] = square.corner(k);
                }
            }
        }
        places
    }

    pub(crate) fn square(&self, cell: &Cell) -> Square {
        self.square_of(cell.key)
    }

    fn square_of(&self, key: Key) -> Square {
        let unit = Square {
            min: [0.0; 2],
            side: 1.0,
        };
        self.root.map_or(unit, |root| Square::of(root, key))
    }

    /// The middle of the copper in a square.
    pub(crate) fn middle(&self, cell: &Cell) -> Xy {
        let sq = self.square(cell);
        [0, 1].map(|k| sq.min[k] + sq.side * cell.moments[k + 1] / cell.moments[0])
    }

    /// Whether a piece of copper has its square to itself.
    pub(crate) fn alone(&self, i: usize) -> bool {
        let same = |j: Option<usize>| j.and_then(|j| self.codes.get(j)) == Some(&self.codes[i]);
        !same(i.checked_sub(1)) && !same(Some(i + 1))
    }

    /// Takes over an answer from another mesh of the same copper.
    pub(crate) fn carry(&self, old: &Sheet, values: &[f64], out: &mut [f64]) {
        let nodes = old.spread_out(values);
        for c in &self.cells {
            let sq = self.square(c);
            let Some(from) = old.near(self.middle(c)) else { continue };
            let cell = &old.cells[from];
            let big = old.square(cell);
            for (k, &n) in c.nodes.iter().enumerate() {
                let [(i, _)] = self.ties(n) else { continue };
                let w = corner_weights(big.local(sq.corner(k)));
                out[*i as usize] = (0..4).map(|q| w[q] * nodes[cell.nodes[q] as usize]).sum();
            }
        }
    }
}
