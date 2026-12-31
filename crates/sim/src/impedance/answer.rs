//! Solving a cross-section, and what comes out.

use super::dense::Square;
use super::field::{self, Field};
use super::modes::{Crosstalk, Matrices, Mode, Pair};
use super::section::Section;
use super::shape::{Shape, shape};
use super::stackup::Stackup;
use super::trust::Trust;
use crate::Problem;

/// Everything known about a cross-section. Tracks are counted as in [`Section::tracks`].
#[derive(Clone, Debug)]
pub struct Answer {
    /// Each track by itself, while the others carry no current.
    pub tracks: Vec<Mode>,
    /// When there are two tracks.
    pub pair: Option<Pair>,
    /// Farads per metre. Cells off the diagonal are negative.
    pub capacitance: Vec<Vec<f64>>,
    /// Henries per metre, without the field inside the copper.
    pub inductance: Vec<Vec<f64>>,
    /// Ohms: the voltages of a wave for the currents it carries.
    pub impedance: Vec<Vec<f64>>,
    pub trust: Trust,
    crosstalk: Vec<Vec<Crosstalk>>,
}

impl Answer {
    /// What a step on the loud track leaves on the quiet one. `None` for the same track, or one
    /// that is not there.
    pub fn crosstalk(&self, quiet: usize, loud: usize) -> Option<Crosstalk> {
        let found = self.crosstalk.get(quiet)?.get(loud)?;
        (quiet != loud).then_some(*found)
    }

    /// The figure people ask for: differential for a pair, and the first track's own otherwise.
    pub fn main(&self) -> &Mode {
        self.pair.as_ref().map_or(&self.tracks[0], |p| &p.differential)
    }
}

/// Works out a cross-section on two grids, and says how far they differ.
pub fn solve(stack: &Stackup, section: &Section) -> Result<Answer, Problem> {
    let shape = shape(stack, section)?;
    let (fine, matrices) = on_grid(&shape, 1.0)?;
    let (_, coarse) = on_grid(&shape, 0.5)?;
    let apart = |i: usize| (coarse.impedance.at(i, i) / matrices.impedance.at(i, i) - 1.0).abs();
    let grid_error = (0..shape.direct.len()).map(apart).fold(0.0, f64::max);
    let mut out = answer(&shape, &fine, &matrices);
    out.trust = Trust::new(stack, section, &shape, &out.tracks[0], grid_error);
    Ok(out)
}

/// The same on one grid of a given fineness, without a word on how far to trust it: for many sections at once, where
/// 0.6 of the usual grid moves the figures by up to 0.26 % (`tests/care.rs`).
pub fn solve_on_grid(stack: &Stackup, section: &Section, fineness: f64) -> Result<Answer, Problem> {
    let shape = shape(stack, section)?;
    let (field, matrices) = on_grid(&shape, fineness)?;
    Ok(answer(&shape, &field, &matrices))
}

pub(super) fn on_grid(shape: &Shape, fineness: f64) -> Result<(Field, Matrices), Problem> {
    let failed = || Problem::new("Couldn't solve the field around this track.");
    let field = field::solve(shape, fineness).ok_or_else(failed)?;
    let matrices = Matrices::new(&field).ok_or_else(failed)?;
    Ok((field, matrices))
}

/// The answer from one grid, before anything is known of how far to trust it.
pub(super) fn answer(shape: &Shape, field: &Field, matrices: &Matrices) -> Answer {
    let rows = |m: &Square| m.cells.chunks(m.size).map(<[f64]>::to_vec).collect();
    let count = shape.direct.len();
    let row = |i: usize| (0..count).map(|j| matrices.crosstalk(i, j)).collect();
    Answer {
        tracks: matrices.singles(field, &shape.direct),
        pair: matrices.pair(field, &shape.direct),
        capacitance: rows(&matrices.capacitance),
        inductance: rows(&matrices.inductance),
        impedance: rows(&matrices.impedance),
        trust: Trust::default(),
        crosstalk: (0..count).map(row).collect(),
    }
}
