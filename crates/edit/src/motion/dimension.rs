//! Moving what a dimension measures. Its lines and its text are moved like any others.
//!
//! Ported from `Rotate` and `Mirror` in KiCad's `pcbnew/pcb_dimension.cpp`. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::Motion;

pub(crate) fn move_dimension(d: &mut Dimension, motion: Motion) {
    d.start = motion.point(d.start);
    d.end = motion.point(d.end);
    match &mut d.kind {
        // Along x or y it keeps to one of them, whichever is nearer after a turn.
        DimensionKind::Orthogonal { is_upright } => {
            let out = if *is_upright {
                Point::new(MM, 0)
            } else {
                Point::new(0, MM)
            };
            let out = motion.point(out) - motion.point(Point::ZERO);
            *is_upright = out.x.abs() > out.y.abs();
            d.height *= if *is_upright { out.x } else { out.y }.signum();
        }
        _ if motion.is_over() => d.height = -d.height,
        _ => {}
    }
}
