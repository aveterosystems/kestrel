//! An outline of the board that is not there, not closed, or crosses itself.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_misc.cpp` and from
//! `TestBoardOutlinesGraphicItems` in `pcbnew/convert_shape_list_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerKind, Nm, Point, Shape, ShapeKind};
use ecad_rules::Item;
use ecad_rules::shape::RingFaultKind;

use super::{Check, Finding, Kind, Limit, Scene, Subject, item_of, items, never_near, position};

/// Drawings up to this size are leftovers that nobody can see.
const LEAST: Nm = 1_000;

pub(super) const OUTLINE: Check = Check {
    kinds: &[Kind::InvalidOutline],
    subjects: |scene| {
        let mut subjects = items(scene, |scene, item| edge(scene, item).is_some());
        subjects.push(Subject::Board);
        subjects
    },
    reach: never_near,
    run: |scene, subject, out| match item_of(scene, subject) {
        Some((id, item)) => {
            if let Some(size) = edge(scene, item).and_then(size).filter(|&size| size <= LEAST as f64) {
                let finding = Finding::new(Kind::InvalidOutline, [id], position(item));
                out.push(finding.measured(Limit::AtLeast(LEAST), size).noting("too small to see"));
            }
        }
        None => whole(scene, out),
    },
};

fn edge<'a>(scene: &Scene, item: Item<'a>) -> Option<&'a Shape> {
    match item {
        Item::Shape(s, _) if scene.kind(s.layer) == Some(LayerKind::Edge) => Some(s),
        _ => None,
    }
}

fn size(shape: &Shape) -> Option<f64> {
    match &shape.kind {
        ShapeKind::Line { start, end } => Some(start.distance(*end)),
        ShapeKind::Rect { a, b, .. } => Some(a.distance(*b)),
        ShapeKind::Circle { radius, .. } => Some(*radius as f64),
        ShapeKind::Arc(arc) => Some(arc.start.distance(arc.mid) + arc.mid.distance(arc.end)),
        ShapeKind::Polygon(_) | ShapeKind::Bezier(_) => None,
    }
}

fn whole(scene: &Scene, out: &mut Vec<Finding>) {
    if !scene
        .boundary
        .edges
        .iter()
        .any(|e| scene.item(e.id).is_some_and(|i| edge(scene, i).is_some()))
    {
        let at = scene.board.footprints.first().map_or(Point::ZERO, |f| f.place.at);
        out.push(Finding::new(Kind::InvalidOutline, [], at).noting("the board has no edge"));
    }
    for fault in scene.boundary.faults() {
        let mut shapes = fault.shapes.to_vec();
        shapes.dedup();
        let note = match fault.kind {
            RingFaultKind::Open => "not closed",
            RingFaultKind::Crossing => "crosses itself",
        };
        out.push(Finding::new(Kind::InvalidOutline, shapes, fault.at).noting(note));
    }
}
