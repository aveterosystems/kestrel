//! The field of a current by the law of Biot and Savart, H = 1/(4π) ∫ I dl × r / r³ (J. D. Jackson, *Classical
//! Electrodynamics*, 3rd ed., Wiley 1999, §5.2), added up over every piece. A via has the exact field of a straight
//! piece of wire.
//!
//! Further from a layer its fine detail can't be told apart, so each layer is first gathered on squares of a fifth of
//! the distance. Each piece is shared out between the nearest of them by cubic interpolation, which changes neither its
//! place nor how far it spreads.

use std::f64::consts::PI;

use rayon::prelude::*;

use crate::loops::{Currents, Level, Upright, length};

/// Squares that currents are gathered on, as a share of the distance to the plane. The tests hold this to 0.05 dB.
const GATHERED: f64 = 0.2;
/// Numbers worked on at once.
const LANES: usize = 8;

/// The current as one plane sees it: each level on squares as coarse as the distance allows.
pub(super) struct Gathered<'a> {
    layers: Vec<Layer>,
    upright: &'a [Upright],
    depth: f64,
}

/// The currents of a level that aren't zero, side by side for the sums. `above` is the plane's depth less theirs.
struct Layer {
    above: f32,
    x: Vec<f32>,
    y: Vec<f32>,
    along_x: Vec<f32>,
    along_y: Vec<f32>,
}

impl<'a> Gathered<'a> {
    pub(super) fn new(currents: &'a Currents, depth: f64) -> Self {
        let layers = currents
            .levels
            .par_iter()
            .map(|level| Layer::new(currents, level, depth));
        Self {
            layers: layers.collect(),
            upright: &currents.upright,
            depth,
        }
    }

    /// From the plane to the nearest level with current.
    pub(super) fn nearest(&self) -> f64 {
        let all = self.layers.iter().filter(|l| !l.x.is_empty());
        all.map(|l| f64::from(l.above.abs())).fold(f64::MAX, f64::min)
    }

    /// How strong the field is on a grid of places.
    pub(super) fn over(
        &self,
        first: [f64; 2],
        step: f64,
        [columns, rows]: [usize; 2],
        is_near: impl Fn([f64; 2]) -> bool + Sync,
    ) -> Vec<f32> {
        let one = |n: usize| {
            let at = [n % columns, n / columns];
            let at = [0, 1].map(|k| first[k] + at[k] as f64 * step);
            match is_near(at) {
                true => length(self.at(at)) as f32,
                false => f32::NAN,
            }
        };
        (0..columns * rows).into_par_iter().map(one).collect()
    }

    pub(super) fn at(&self, at: [f64; 2]) -> [f64; 3] {
        let mut field = [0.0; 3];
        for layer in &self.layers {
            field.iter_mut().zip(layer.at(at)).for_each(|(f, v)| *f += v);
        }
        for piece in self.upright {
            let [x, y] = piece.field([at[0], at[1], self.depth]);
            field[0] += x;
            field[1] += y;
        }
        field
    }
}

impl Layer {
    fn new(currents: &Currents, level: &Level, depth: f64) -> Self {
        let above = depth - level.depth;
        let by = ((above.abs() * GATHERED / currents.side).floor()).max(1.0);
        let rows = level.squares.len() / currents.columns;
        // One square more before the first, and two after the last.
        let columns = (currents.columns as f64 / by) as usize + 4;
        let mut squares = vec![[0.0f64; 2]; columns * ((rows as f64 / by) as usize + 4)];
        for (n, piece) in level.squares.iter().enumerate().filter(|(_, p)| **p != [0.0; 2]) {
            let place = [n % currents.columns, n / currents.columns].map(|v| v as f64 / by);
            let [across, down] = place.map(|v| shares(v.fract()));
            let corner = place[1] as usize * columns + place[0] as usize;
            for (row, down) in down.into_iter().enumerate() {
                for (column, across) in across.into_iter().enumerate() {
                    let square = &mut squares[corner + row * columns + column];
                    (0..2).for_each(|k| square[k] += f64::from(piece[k]) * across * down);
                }
            }
        }
        let (mut out, side) = (Self::empty(above), by * currents.side);
        for (n, [x, y]) in squares.into_iter().enumerate().filter(|(_, p)| *p != [0.0; 2]) {
            out.x.push(((n % columns) as f64 * side - side) as f32);
            out.y.push(((n / columns) as f64 * side - side) as f32);
            out.along_x.push(x as f32);
            out.along_y.push(y as f32);
        }
        // Whole lanes, the last filled up with places that carry nothing.
        let whole = out.x.len().next_multiple_of(LANES);
        for all in [&mut out.x, &mut out.y, &mut out.along_x, &mut out.along_y] {
            all.resize(whole, 0.0);
        }
        out
    }

    fn empty(above: f64) -> Self {
        Self {
            above: above as f32,
            x: vec![],
            y: vec![],
            along_x: vec![],
            along_y: vec![],
        }
    }

    fn at(&self, at: [f64; 2]) -> [f64; 3] {
        let [px, py] = at.map(|v| v as f32);
        let z = self.above;
        let mut sums = [[0.0f32; LANES]; 3];
        let places = self.x.as_chunks::<LANES>().0.iter().zip(self.y.as_chunks::<LANES>().0);
        let along = self
            .along_x
            .as_chunks::<LANES>()
            .0
            .iter()
            .zip(self.along_y.as_chunks::<LANES>().0);
        for ((x, y), (ix, iy)) in places.zip(along) {
            for k in 0..LANES {
                let (dx, dy) = (px - x[k], py - y[k]);
                let square = dx * dx + dy * dy + z * z;
                let by = 1.0 / (square * square.sqrt());
                // I dl × r, with no current along z.
                sums[0][k] += iy[k] * by;
                sums[1][k] += ix[k] * by;
                sums[2][k] += (ix[k] * dy - iy[k] * dx) * by;
            }
        }
        let [x, y, across] = sums.map(|s| s.iter().map(|v| f64::from(*v)).sum::<f64>() / (4.0 * PI));
        [x * f64::from(z), -y * f64::from(z), across]
    }
}

impl Upright {
    /// The field of a straight piece along z, which has none along z itself. `at` is above or below all of it.
    fn field(&self, at: [f64; 3]) -> [f64; 2] {
        let [x, y] = [at[0] - self.at[0], at[1] - self.at[1]];
        let flat = x * x + y * y;
        // How far up both ends are. The field is I (u₁/r₁ − u₀/r₀) / (4π ρ) round the piece, written so that nothing
        // cancels right over it.
        let up = self.depths.map(|z| (z - at[2]).abs());
        let far = up.map(|u| (u * u + flat).sqrt());
        let between = (up[1] * up[1] - up[0] * up[0]) / (far[0] * far[1] * (up[1] * far[0] + up[0] * far[1]));
        let way = if self.depths[0] < at[2] { -1.0 } else { 1.0 };
        let by = self.amps * way * between / (4.0 * PI);
        [-y * by, x * by]
    }
}

/// How a piece is shared out between the square before the one it is in, that one and the two after, by the cubic through
/// them (Lagrange's weights). `past` is how far it is past the middle of its own.
fn shares(past: f64) -> [f64; 4] {
    let x = past;
    [
        -x * (x - 1.0) * (x - 2.0) / 6.0,
        (x + 1.0) * (x - 1.0) * (x - 2.0) / 2.0,
        -(x + 1.0) * x * (x - 2.0) / 2.0,
        (x + 1.0) * x * (x - 1.0) / 6.0,
    ]
}
