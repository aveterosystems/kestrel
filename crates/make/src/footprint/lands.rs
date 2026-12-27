//! A pad from the lead that stands on it.
//!
//! Ported from KiCad's footprint generator, `src/generators/tools/footprint/ipc_pad_size_calculators.py` and
//! `src/kilibs/util/toleranced_size.py`. Copyright The KiCad Librarian Team. GPL-3.0-or-later.

use ecad_model::to_mm;

use super::{Size, goals::Goals};

/// How exactly the board is made, in millimetres. KiCad's generator takes the same.
const BOARD: f64 = 0.1;
/// How exactly parts are placed.
const PLACING: f64 = 0.05;

/// A distance in millimetres with its limits, and the tolerance to expect of it when several add up.
#[derive(Clone, Copy, Debug)]
pub(super) struct Range {
    least: f64,
    most: f64,
    /// The root of the sum of the squares, as it is unlikely that all are at their worst at once.
    likely: f64,
}

impl From<Size> for Range {
    fn from(size: Size) -> Self {
        let (least, most) = (to_mm(size.least), to_mm(size.most));
        Self {
            least,
            most,
            likely: most - least,
        }
    }
}

impl Range {
    /// What is left of it without a length at both its ends.
    pub fn without_twice(self, length: Size) -> Self {
        let length = Self::from(length);
        Self {
            least: self.least - 2. * length.most,
            most: self.most - 2. * length.least,
            likely: self.likely.hypot(length.likely * 2f64.sqrt()),
        }
    }

    /// Half of what the worst case has over the likely one.
    fn spare(self) -> f64 {
        ((self.most - self.least) - self.likely) / 2.
    }

    /// The most that a pad has to reach out for it, with the tolerances of the board and of placing.
    fn outer(self) -> f64 {
        self.least + self.spare() + self.with_board()
    }

    /// The least that a gap may be for it.
    fn inner(self) -> f64 {
        self.most - self.spare() - self.with_board()
    }

    fn with_board(self) -> f64 {
        (self.likely.powi(2) + BOARD.powi(2) + PLACING.powi(2)).sqrt()
    }
}

/// Two pads across from each other, in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lands {
    /// Between them.
    pub gap: f64,
    /// Over both.
    pub span: f64,
    /// Of each, along the row.
    pub width: f64,
}

impl Lands {
    /// For leads whose tips are `span` apart, `length` long and `width` wide:
    ///
    /// - span = least span + 2 toes + √(C² + F² + P²)
    /// - gap = most distance between the leads − 2 heels − √(C² + F² + P²)
    /// - width = least width + 2 sides + √(C² + F² + P²)
    ///
    /// where C is the tolerance of that size, F of the board and P of placing.
    pub fn new(span: Range, length: Size, width: Size, goals: &Goals) -> Self {
        let between = span.without_twice(length);
        let [toe, heel, side] = goals.round;
        Self {
            gap: to_step(between.inner() - 2. * goals.heel, heel),
            span: to_step(span.outer() + 2. * goals.toe, toe),
            width: to_step(Range::from(width).outer() + 2. * goals.side, side),
        }
    }

    /// The length of one, and how far from the middle it is.
    pub fn length_and_place(self) -> (f64, f64) {
        ((self.span - self.gap) / 2., (self.span + self.gap) / 4.)
    }
}

fn to_step(length: f64, step: f64) -> f64 {
    (length / step).round_ties_even() * step
}
