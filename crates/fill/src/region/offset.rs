//! Growing and shrinking.
//!
//! The settings are those of `SHAPE_POLY_SET::inflate2` in KiCad's
//! `libs/kimath/src/geometry/shape_poly_set.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::f64::consts::PI;

use clipper2_rust::{ClipType, Clipper64, ClipperOffset, EndType, FillRule, JoinType, Paths64};
use ecad_model::Nm;

use super::{Region, from_paths, to_paths};
use crate::outline::segments;

/// What happens where two sides move apart.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Corner {
    /// Cut straight across, which makes fewer points.
    Cut,
    Round,
}

fn join(corner: Corner) -> JoinType {
    match corner {
        Corner::Cut => JoinType::Square,
        Corner::Round => JoinType::Round,
    }
}

impl Region {
    /// Every edge moved outwards by `by`, or inwards when it is below zero.
    pub fn grown(&self, by: Nm, corner: Corner, tolerance: Nm) -> Self {
        if self.is_empty() || by == 0 {
            return self.clone();
        }
        let radius = by.abs() as f64;
        let count = segments(radius, tolerance).max(6);
        let stray = radius * (1.0 - (PI / count as f64).cos());
        let mut offset = ClipperOffset::new(2.0, stray, false, false);
        offset.add_paths(&to_paths(&self.rings), join(corner), EndType::Polygon);
        let mut grown = Paths64::new();
        offset.execute(by as f64, &mut grown);
        from_paths(grown)
    }

    /// The same with round corners, and without points in the middle of a straight side.
    pub fn grown_tidy(&self, by: Nm, tolerance: Nm) -> Self {
        let grown = self.grown(by, Corner::Round, tolerance);
        let mut clipper = Clipper64::new();
        clipper.set_preserve_collinear(false);
        clipper.add_subject(&to_paths(&grown.rings));
        let mut tidy = Paths64::new();
        clipper.execute(ClipType::Union, FillRule::Positive, &mut tidy, None);
        from_paths(tidy)
    }
}
