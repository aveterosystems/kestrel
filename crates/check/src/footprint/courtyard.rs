//! Whether a footprint has a courtyard, and whether its lines close round an area.
//!
//! As `FOOTPRINT::BuildCourtyardCaches` in KiCad's `pcbnew/footprint.cpp` joins them.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, Layer, LayerKind, Nm, Point, Side};
use ecad_rules::shape::{RingFaultKind, close};

use super::{Finding, Subject};

/// How far the ends of two lines may be apart and still be joined, as KiCad has it.
const GAP: Nm = 20_000;

pub(super) fn check(f: &Footprint, layers: &[Layer]) -> Vec<Finding> {
    let on = |side: Side| {
        let is_courtyard = |n: &usize| {
            let layer = layers.get(f.shapes[*n].layer.0 as usize);
            layer.is_some_and(|l| l.kind == LayerKind::Courtyard && l.side == side)
        };
        (0..f.shapes.len()).filter(is_courtyard).collect::<Vec<_>>()
    };
    let (top, bottom) = (on(Side::Top), on(Side::Bottom));
    if top.is_empty() && bottom.is_empty() {
        let text = "There is no courtyard on F.CrtYd.".to_owned();
        return vec![Finding {
            text,
            subjects: vec![],
            at: Point::ZERO,
        }];
    }
    [top, bottom].iter().flat_map(|drawn| faults(f, drawn)).collect()
}

/// Where the courtyard drawn by these shapes does not close, or crosses itself.
fn faults(f: &Footprint, drawn: &[usize]) -> Vec<Finding> {
    let shapes: Vec<_> = drawn.iter().map(|&n| (&f.shapes[n], f.place)).collect();
    let rings = close(&shapes, GAP);
    let words = |kind| match kind {
        RingFaultKind::Open => "The courtyard is not closed here.",
        RingFaultKind::Crossing => "The courtyard crosses itself here.",
    };
    rings
        .faults
        .iter()
        .map(|fault| {
            let (a, b) = (drawn[fault.shapes.0], drawn[fault.shapes.1]);
            let mut subjects = vec![Subject::Shape(a), Subject::Shape(b)];
            subjects.dedup();
            Finding {
                text: words(fault.kind).to_owned(),
                subjects,
                at: fault.at,
            }
        })
        .collect()
}
