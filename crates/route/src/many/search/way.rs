//! A way from one place to another, over the grid and through vias.

use crate::many::board::grid::{Grid, Place};

/// One place of a way. The highest bit says that the track is narrow there, and the next that a small via led there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::many) struct Step(u32);

const NARROW: u32 = 1 << 31;
const SMALL: u32 = 1 << 30;

impl Step {
    pub fn new(place: Place, is_narrow: bool) -> Self {
        Self(place | if is_narrow { NARROW } else { 0 })
    }

    pub fn place(self) -> Place {
        self.0 & !(NARROW | SMALL)
    }

    pub fn is_narrow(self) -> bool {
        self.0 & NARROW != 0
    }

    /// The same place, reached through a small via.
    pub fn through_small(self) -> Self {
        Self(self.0 | SMALL)
    }

    pub fn is_through_small(self) -> bool {
        self.0 & SMALL != 0
    }
}

/// From where it starts to where it ends. Two steps on one spot and other layers are a via, and two on one place are
/// where the width changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::many) struct Way(pub Vec<Step>);

impl Way {
    pub fn places(&self) -> impl DoubleEndedIterator<Item = Place> + '_ {
        self.0.iter().map(|step| step.place())
    }

    /// The spots of its vias, as places on the first sheet, and whether each is small.
    pub fn vias<'a>(&'a self, grid: &Grid) -> impl Iterator<Item = (Place, bool)> + 'a {
        let sheet = grid.sheet() as u32;
        self.0.windows(2).filter_map(move |pair| {
            let (a, b) = (pair[0].place(), pair[1].place());
            (a != b && a % sheet == b % sheet).then_some((a % sheet, pair[1].is_through_small()))
        })
    }
}
