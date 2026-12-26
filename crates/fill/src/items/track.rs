//! Tracks and vias.

use ecad_model::{LayerId, Nm, Track, TrackShape, Via};

use crate::outline::{Ring, arc_stroke, circle, line_stroke};
use crate::region::turned_out;

pub(crate) fn track_outline(track: &Track, grow: Nm) -> Vec<Ring> {
    let radius = (track.width / 2 + grow) as f64;
    turned_out([match track.shape {
        TrackShape::Line { start, end } => line_stroke(start, end, radius, 0),
        TrackShape::Arc(arc) => arc_stroke(&arc, radius),
    }])
}

/// The via's ring on one layer, grown by `grow`.
pub(crate) fn via_outline(via: &Via, layer: LayerId, grow: Nm) -> Vec<Ring> {
    turned_out([circle(via.at, (via.size_on(layer) / 2 + grow) as f64, 0)])
}

pub(crate) fn via_hole_outline(via: &Via, grow: Nm) -> Vec<Ring> {
    turned_out([circle(via.at, (via.drill / 2 + grow) as f64, 0)])
}
