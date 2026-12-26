//! Tracks that are too narrow or too wide, pieces of track of a bad length, and vias of a bad size.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_track_width.cpp`,
//! `drc_test_provider_track_segment_length.cpp` and `drc_test_provider_via_diameter.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Point, Track, TrackShape};
use ecad_rules::{Constraint, Item};

use super::neck_downs::is_neck;
use super::{Check, Kind, Measured, item_of, items, never_near, out_of_range};

pub(super) const TRACK_WIDTH: Check = Check {
    kinds: &[Kind::TrackWidth],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Track(_))),
    reach: never_near,
    run: |scene, subject, out| {
        if let Some((id, item @ Item::Track(t))) = item_of(scene, subject) {
            let asked = scene.rules.ask(Constraint::TrackWidth, item, None, Some(t.layer));
            if t.width < asked.least() && is_neck(scene, t) {
                return;
            }
            let found = Measured::one(t.width as f64);
            let finding = out_of_range(Kind::TrackWidth, vec![id], middle(t), &asked, found);
            out.extend(finding.map(|f| f.on(t.layer)));
        }
    },
};

pub(super) const SEGMENT_LENGTH: Check = Check {
    kinds: &[Kind::TrackSegmentLength],
    subjects: |scene| match scene.rules.has_custom(Constraint::TrackSegmentLength) {
        true => items(scene, |_, item| matches!(item, Item::Track(_))),
        false => Vec::new(),
    },
    reach: never_near,
    run: |scene, subject, out| {
        if let Some((id, item @ Item::Track(t))) = item_of(scene, subject) {
            let asked = scene
                .rules
                .ask(Constraint::TrackSegmentLength, item, None, Some(t.layer));
            let found = Measured::one(length(t));
            let finding = out_of_range(Kind::TrackSegmentLength, vec![id], middle(t), &asked, found);
            out.extend(finding.map(|f| f.on(t.layer)));
        }
    },
};

pub(super) const VIA_DIAMETER: Check = Check {
    kinds: &[Kind::ViaDiameter],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Via(_))),
    reach: never_near,
    run: |scene, subject, out| {
        if let Some((id, item @ Item::Via(v))) = item_of(scene, subject) {
            for (layers, size) in v.sizes() {
                let layer = layers.iter().next().unwrap_or(v.span.0);
                let asked = scene.rules.ask(Constraint::ViaDiameter, item, None, Some(layer));
                let found = Measured::one(size as f64);
                let finding = out_of_range(Kind::ViaDiameter, vec![id], v.at, &asked, found);
                out.extend(finding.map(|f| if v.others.is_empty() { f } else { f.on(layer) }));
            }
        }
    },
};

/// The middle of a straight track. Arcs are told by their start, as in KiCad.
pub(super) fn middle(track: &Track) -> Point {
    match track.shape {
        TrackShape::Line { start, end } => Point::new((start.x + end.x) / 2, (start.y + end.y) / 2),
        TrackShape::Arc(arc) => arc.start,
    }
}

pub(super) fn length(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => match arc.sweep() {
            Some(sweep) => sweep.radius * sweep.by.abs(),
            None => arc.start.distance(arc.end),
        },
    }
}
