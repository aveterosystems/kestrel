//! The voltage between two planes while the edge of a signal goes past a via.
//!
//! The field is worked out once at each of the frequencies that the edge is made of. What it is at any moment is their
//! sum, each with a weight of its own that goes by the time alone. So a picture that moves needs no more work than that
//! sum, and shows nothing that was not worked out.

use std::f64::consts::SQRT_2;

use ecad_model::{LayerId, Point};
use rayon::prelude::*;

use super::edge::Edge;
use super::planes::{Field, Lines, Number, Planes, Store};

/// How many cells the square has along a side.
const CELLS: usize = 128;
/// The square goes at least and at most this far from its middle, in metres.
const NEAREST: f64 = 3e-3;
const FURTHEST: f64 = 12e-3;

/// The voltage in the space between two planes, over a square around a via.
#[derive(Clone, Debug)]
pub struct Moving {
    /// The upper plane, and the lower one.
    pub layers: [LayerId; 2],
    pub middle: Point,
    /// How long a side of the square is, in nanometres.
    pub side: f64,
    /// How many cells there are along a side.
    pub cells: usize,
    /// For each frequency, the real and the imaginary part of each cell, row by row from the least x and y. They stand
    /// for the middle of the cell, and are nought in metal and in openings.
    pub parts: Vec<Vec<[f32; 2]>>,
    edge: Edge,
}

/// How the voltage of a [`Moving`] comes and goes. Times are in seconds after the middle of the edge.
pub struct Course {
    /// The most volts there are anywhere, as a share of the signal's own step.
    pub most: f32,
    pub peak: f64,
    /// The first moment, and the one after which less than a thirtieth of the most is left.
    pub span: [f64; 2],
}

/// What is left of the most volts when there is nothing more to see.
const LEFT: f32 = 1.0 / 30.0;

impl Moving {
    /// What each part counts for at a moment. The voltage of a cell, as a share of the signal's own step, is the sum of
    /// the real parts of its figures times these.
    pub fn weights(&self, seconds: f64) -> Vec<[f32; 2]> {
        let weights = self.edge.weights(seconds);
        weights.iter().map(|w| [w.re as f32, w.im as f32]).collect()
    }

    /// The voltage of a cell at a moment.
    pub fn volts(&self, cell: usize, weights: &[[f32; 2]]) -> f32 {
        let all = self.parts.iter().zip(weights);
        all.map(|(part, w)| part[cell][0] * w[0] - part[cell][1] * w[1]).sum()
    }

    /// The most volts there are anywhere, when that is, and how it goes on until hardly anything is left.
    pub fn course(&self) -> Course {
        const MOMENTS: usize = 60;
        let [from, to] = self.edge.span();
        let at = |i: usize| {
            let seconds = from + (to - from) * i as f64 / MOMENTS as f64;
            let weights = self.weights(seconds);
            let volts = (0..self.cells * self.cells).map(|cell| self.volts(cell, &weights).abs());
            (volts.fold(0.0, f32::max), seconds)
        };
        let all: Vec<(f32, f64)> = (0..=MOMENTS).into_par_iter().map(at).collect();
        let higher = |a: (f32, f64), b: &(f32, f64)| if b.0 > a.0 { *b } else { a };
        let (most, peak) = all.iter().fold((0.0, from), higher);
        // One moment later than the last that shows, so that it is seen to go.
        let last = all
            .iter()
            .rposition(|m| m.0 > most * LEFT)
            .map_or(MOMENTS, |i| (i + 1).min(MOMENTS));
        Course {
            most,
            peak,
            span: [from, all[last].1],
        }
    }
}

/// For each space between two planes, from the top. `None` where the figures are beyond what can be worked out.
pub fn moving(
    planes: &Planes,
    layers: &[LayerId],
    middle: Point,
    lines: &Lines,
    edge: Edge,
    store: &Store,
) -> Option<Vec<Moving>> {
    let between = |hertz: &Number| Field::between(planes, *hertz, lines, store);
    let frequencies = edge.frequencies();
    let fields: Vec<Vec<Field>> = frequencies.par_iter().map(between).collect::<Option<_>>()?;
    let of_space = |space: usize| {
        let half = (edge.reach(planes.gaps[space].permittivity) / 2.0).clamp(NEAREST, FURTHEST);
        let parts: Option<Vec<_>> = fields.iter().map(|all| cells(&all[space], half)).collect();
        Some(Moving {
            layers: [layers[space], layers[space + 1]],
            middle,
            side: 2.0 * half * 1e9,
            cells: CELLS,
            parts: parts?,
            edge,
        })
    };
    (0..planes.gaps.len()).map(of_space).collect()
}

/// The field over a square that goes `half` metres from its middle to each side.
fn cells(field: &Field, half: f64) -> Option<Vec<[f32; 2]>> {
    let place = |i: usize| ((i as f64 + 0.5) / CELLS as f64 * 2.0 - 1.0) * half;
    let at = |cell: usize| [place(cell % CELLS), place(cell / CELLS)];
    let all = field.many_volts(half * SQRT_2, CELLS * CELLS, at);
    let one = |volts: Option<Number>| {
        let volts = volts.unwrap_or(Number::ZERO);
        volts.is_finite().then_some([volts.re as f32, volts.im as f32])
    };
    all.into_iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a capacitor in series lets through falls by e in each of its time constants.
    #[test]
    fn it_goes_on_until_hardly_anything_is_left() {
        let edge = Edge::from_10_to_90(50e-12);
        let sigma = edge.span()[1] / 10.0;
        let of = |fall: f64| {
            let passes = |hertz: &Number| {
                let by = Number::I * *hertz * 2.0 * std::f64::consts::PI * fall;
                let through = by / (by + 1.0);
                vec![[through.re as f32, through.im as f32]]
            };
            let parts = edge.frequencies().iter().map(passes).collect();
            let (layers, middle) = ([LayerId(0), LayerId(2)], Point::ZERO);
            let moving = Moving {
                layers,
                middle,
                side: 1.0,
                cells: 1,
                parts,
                edge,
            };
            moving.course()
        };
        // The middle of the edge is at nought, and half of the square of σ over the fall comes on top.
        let quick = of(sigma);
        let gone = (30.0 / f64::from(quick.most)).ln() * sigma + sigma / 2.0;
        assert!(
            (quick.span[1] - gone).abs() < 0.5 * sigma,
            "{:e} for {gone:e}",
            quick.span[1]
        );
        assert!(quick.peak > 0.0 && quick.peak < 2.0 * sigma && quick.most < 1.0);
        // One that lasts longer than there is a picture of goes on to the end.
        assert!((of(20.0 * sigma).span[1] / edge.span()[1] - 1.0).abs() < 1e-9);
    }
}
