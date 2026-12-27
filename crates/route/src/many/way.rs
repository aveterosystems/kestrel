//! A way from one place to another, over the grid and through vias.

use super::grid::{Grid, Place};

/// One place of a way. The highest bit says that the track is narrow there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Step(u32);

const NARROW: u32 = 1 << 31;

impl Step {
    pub fn new(place: Place, is_narrow: bool) -> Self {
        Self(place | if is_narrow { NARROW } else { 0 })
    }

    pub fn place(self) -> Place {
        self.0 & !NARROW
    }

    pub fn is_narrow(self) -> bool {
        self.0 & NARROW != 0
    }
}

/// From where it starts to where it ends. Two steps on one spot and other layers are a via, and two on one place are
/// where the width changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Way(pub Vec<Step>);

impl Way {
    pub fn places(&self) -> impl DoubleEndedIterator<Item = Place> + '_ {
        self.0.iter().map(|step| step.place())
    }

    /// The spots of its vias, as places on the first sheet.
    pub fn vias<'a>(&'a self, grid: &Grid) -> impl Iterator<Item = Place> + 'a {
        let sheet = grid.sheet() as u32;
        let pairs = self.0.windows(2).map(|pair| (pair[0].place(), pair[1].place()));
        pairs
            .filter(move |(a, b)| a != b && a % sheet == b % sheet)
            .map(move |(a, _)| a % sheet)
    }
}
