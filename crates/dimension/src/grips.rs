//! The places a dimension is taken by, and what dragging one of them makes of it.
//!
//! Ported from the `*_DIMENSION_POINT_EDIT_BEHAVIOR` classes in KiCad's `pcbnew/tools/pcb_point_editor.cpp`.
//! Copyright (C) 2013-2021 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::*;

use crate::drawing::crossbar;
use crate::placing::{crossbar_to, end_at, knee};

/// A part of a dimension that can be dragged by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// What is measured from, and to.
    Start,
    End,
    /// Either end of the crossbar.
    Crossbar,
    /// Where the line of a radius bends towards its text.
    Bend,
    Text,
}

/// The grips of a dimension and where they are.
pub fn grips(dimension: &Dimension) -> Vec<(Grip, Point)> {
    let mut all = vec![(Grip::Start, dimension.start), (Grip::End, dimension.end)];
    if has_crossbar(dimension) {
        let (_, bar) = crossbar(dimension);
        all.extend([(Grip::Crossbar, bar.0), (Grip::Crossbar, bar.1)]);
    }
    if let DimensionKind::Radial { .. } = dimension.kind {
        all.push((Grip::Bend, knee(dimension)));
    }
    all.extend(dimension.text.as_ref().map(|text| (Grip::Text, text.at)));
    all
}

/// Takes a grip somewhere. The text and the lines follow once it is [settled](crate::settle).
pub fn drag(dimension: &mut Dimension, grip: Grip, to: Point) {
    match grip {
        Grip::Start => {
            let by = to - dimension.start;
            dimension.start = to;
            match dimension.kind {
                // The crossbar stays where it is, whose height is from here.
                DimensionKind::Orthogonal { is_upright } => dimension.height -= if is_upright { by.x } else { by.y },
                DimensionKind::Centre => dimension.end = dimension.end + by,
                _ => {}
            }
        }
        // It goes on measuring across, or down.
        Grip::End if matches!(dimension.kind, DimensionKind::Orthogonal { .. }) => dimension.end = to,
        Grip::End => end_at(dimension, to),
        Grip::Crossbar => crossbar_to(dimension, to),
        Grip::Bend => {
            let was = knee(dimension);
            let (way, past) = (dimension.end - dimension.start, to - dimension.end);
            let along = way.x as f64 * past.x as f64 + way.y as f64 * past.y as f64;
            let on = (along / Point::ZERO.distance(way).max(1.0)).round().max(0.0) as Nm;
            dimension.kind = DimensionKind::Radial { on };
            let by = knee(dimension) - was;
            dimension.text.iter_mut().for_each(|text| text.at = text.at + by);
        }
        Grip::Text => {
            if has_crossbar(dimension) {
                dimension.text_place = TextPlace::Free;
            }
            if let Some(text) = &mut dimension.text {
                text.at = to;
            }
        }
    }
}

/// Whether it has a crossbar, which stands at a height of its own.
pub fn has_crossbar(dimension: &Dimension) -> bool {
    matches!(
        dimension.kind,
        DimensionKind::Aligned | DimensionKind::Orthogonal { .. }
    )
}
