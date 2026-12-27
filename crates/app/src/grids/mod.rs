//! The grid of the board: how wide it is, where it starts, and what coordinates are measured from.
//!
//! The width is a setting, as in other programs. Where it starts belongs to the board, and so does the place that
//! drill files are measured from.
//!
//! - `menu`: the list to choose a grid from, and stepping through it
//! - `origins`: setting an origin by a click, resetting it, and the marks for both
//! - `popover`: the small window with all of it

mod menu;
mod origins;
mod popover;
#[cfg(test)]
mod tests;

use ecad_edit::Origin;
use ecad_model::{Board, Grid, MM, Nm, Point};
use serde::{Deserialize, Serialize};

use crate::{settings::Unit, workspace::Workspace};

/// The grids there are to choose from, in the unit that is shown.
const IN_MM: [Nm; 9] = [
    10_000, 25_000, 50_000, 100_000, 250_000, 500_000, MM, 1_270_000, 2_540_000,
];
const IN_MIL: [Nm; 8] = [25_400, 50_800, 127_000, 254_000, 508_000, 635_000, 1_270_000, 2_540_000];

/// What a grid can be.
const STEPS: std::ops::RangeInclusive<Nm> = 1_000..=100 * MM;

/// How many grids of the user's own the list keeps.
const OWN: usize = 5;

/// What coordinates are measured from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MeasuredFrom {
    Page,
    /// As in Altium. It is the corner of the page until it is set.
    #[default]
    Grid,
    Drill,
}

impl MeasuredFrom {
    pub(crate) const ALL: [Self; 3] = [Self::Page, Self::Grid, Self::Drill];

    pub(crate) fn title(self) -> &'static str {
        ["Page corner", "Grid origin", "Drill origin"][self as usize]
    }

    /// Where that is on a board.
    pub(crate) fn on(self, board: &Board) -> Point {
        let origin = match self {
            Self::Page => None,
            Self::Grid => Origin::Grid.of(board),
            Self::Drill => Origin::Drill.of(board),
        };
        origin.unwrap_or_default()
    }
}

/// What is remembered of grids between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Grids {
    step: Nm,
    /// Grids that were typed, the last one first.
    own: Vec<Nm>,
    pub measured_from: MeasuredFrom,
}

impl Default for Grids {
    fn default() -> Self {
        Self {
            step: 100_000,
            own: vec![],
            measured_from: MeasuredFrom::default(),
        }
    }
}

impl Grids {
    /// Without what no grid can be, as the file is one that people can write in.
    pub(crate) fn checked(mut self) -> Self {
        self.own.retain(|step| STEPS.contains(step));
        self.own.truncate(OWN);
        if !STEPS.contains(&self.step) {
            self.step = Self::default().step;
        }
        self
    }

    /// Takes a grid that was typed, which the list has from now on.
    fn take(&mut self, step: Nm) -> Result<(), &'static str> {
        if !STEPS.contains(&step) {
            return Err("The grid must be 0.001 to 100 mm.");
        }
        self.step = step;
        if !IN_MM.contains(&step) && !IN_MIL.contains(&step) {
            self.own.retain(|own| *own != step);
            self.own.insert(0, step);
            self.own.truncate(OWN);
        }
        Ok(())
    }

    pub(crate) fn step(&self) -> Nm {
        self.step
    }

    /// All there are to choose from, from fine to coarse.
    pub(crate) fn all(&self, unit: Unit) -> Vec<Nm> {
        let usual = if unit == Unit::Mm { &IN_MM[..] } else { &IN_MIL[..] };
        let mut all = [usual, &self.own, &[self.step]].concat();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The next finer or coarser one. At the end of the list it stays.
    fn next(&self, unit: Unit, is_coarser: bool) -> Nm {
        let all = self.all(unit);
        let mut found = all.iter().copied();
        let next = match is_coarser {
            true => found.find(|step| *step > self.step),
            false => found.rev().find(|step| *step < self.step),
        };
        next.unwrap_or(self.step)
    }
}

/// A grid in words, without its unit and without noughts that say nothing.
pub(crate) fn step_in_words(step: f64, unit: Unit) -> String {
    let words = unit.show(step, 4);
    words.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Workspace {
    /// The grid of the board, or of the footprint that is open in its place, which starts at its own middle.
    pub(crate) fn grid(&self) -> Grid {
        let origin = if self.in_library_editor() {
            None
        } else {
            self.design.board.grid_origin
        };
        Grid {
            step: self.settings.grids.step,
            origin: origin.unwrap_or_default(),
        }
    }

    /// The nearest place on the grid.
    pub(crate) fn on_grid(&self, at: Point) -> Point {
        self.grid().nearest(at)
    }

    /// The place on the board that coordinates are measured from.
    pub(crate) fn measured_from(&self) -> Point {
        self.settings.grids.measured_from.on(&self.design.board)
    }

    #[cfg(test)]
    pub(crate) fn set_grid_for_test(&mut self, step: Nm) {
        self.settings.grids.step = step;
    }
}
