//! Ways between places all over the board, which say how whole the ground is whatever the nets are.

use ecad_model::{Nm, Point};
use rayon::prelude::*;

use super::returns::Under;
use super::ways::{Place, is_open, shortest};

/// A place on a ground layer.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Foot {
    pub at: Point,
    pub place: Place,
}

/// Ground is looked for this many squares round a place.
const REACH: i64 = 20;
/// Columns and rows of places over the board. With fewer, a cut can slip between them.
const PLACES: [usize; 2] = [12, 10];

impl Under<'_> {
    /// How much longer the ways through the ground are than straight ones, on average between places that are next to
    /// each other.
    pub fn longer(&self) -> f64 {
        let pairs: Vec<[Foot; 2]> = self
            .layers
            .iter()
            .flat_map(|&layer| self.pairs_all_over(layer))
            .collect();
        let share = |[a, b]: &[Foot; 2]| {
            if is_open(self.copper, a.place.0, a.place.1, b.place.1) {
                return Some(0.0);
            }
            let way = shortest(self.copper, a.place, b.place, self.apart, Nm::MAX)?;
            Some((way.length() as f64 / a.at.distance(b.at) - 1.0).max(0.0))
        };
        let shares: Vec<f64> = pairs.par_iter().filter_map(share).collect();
        shares.iter().sum::<f64>() / shares.len().max(1) as f64
    }

    /// Places in rows and columns, each with those beside and below.
    fn pairs_all_over(&self, layer: usize) -> Vec<[Foot; 2]> {
        let grid = &self.copper.grid;
        let [columns, rows] = PLACES;
        let along = |n: usize, of: usize, squares: usize| squares * (2 * n + 1) / (2 * of);
        let place = |(column, row): (usize, usize)| {
            let square = along(row, rows, grid.rows) * grid.columns + along(column, columns, grid.columns);
            self.nearest_ground(grid.middle(square), &[layer])
        };
        let all = (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row)));
        let feet: Vec<Option<Foot>> = all.clone().map(place).collect();
        let foot =
            |(column, row): (usize, usize)| (column < columns && row < rows).then(|| feet[row * columns + column])?;
        let near = |(c, r): (usize, usize)| [(c + 1, r), (c, r + 1)].map(|other| Some([foot((c, r))?, foot(other)?]));
        let pairs = all.flat_map(near).flatten();
        pairs.filter(|[a, b]| a != b).collect()
    }

    /// The ground nearest to a place on some layers, if there is any near.
    pub fn nearest_ground(&self, at: Point, layers: &[usize]) -> Option<Foot> {
        let grid = &self.copper.grid;
        let near = (-REACH..=REACH).flat_map(|y| (-REACH..=REACH).map(move |x| (x, y)));
        let feet = near.filter_map(|(x, y)| {
            let square = grid.square(at + Point::new(x * grid.step, y * grid.step))?;
            let layer = layers.iter().find(|&&n| self.copper.ground[n][square])?;
            Some(Foot {
                at: grid.middle(square),
                place: (*layer, square),
            })
        });
        feet.min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
    }
}
