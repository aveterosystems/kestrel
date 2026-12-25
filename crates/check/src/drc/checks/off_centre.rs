//! Tracks that end on a via but not in its middle.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_connectivity.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Point, Track, TrackShape, Via};
use ecad_rules::{Item, ItemId};

use super::{Check, Finding, Kind, Scene, item_of, items, never_near};

pub(super) const OFF_CENTRE: Check = Check {
    kinds: &[Kind::OffCentreTrack],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Track(_))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Track(track))) = item_of(scene, subject) else {
            return;
        };
        let found = scene.joined_to(id).into_iter().find_map(|other| {
            let Some(Item::Via(via)) = scene.item(other) else {
                return None;
            };
            let on_via = |p: &Point| p.distance(via.at) <= via.size_on(track.layer) as f64 / 2.0;
            let at = ends(track).into_iter().filter(on_via).find(|&p| p != via.at)?;
            (!has_centred_track(scene, other, via, track)).then_some((other, at))
        });
        if let Some((via, at)) = found {
            out.push(Finding::new(Kind::OffCentreTrack, [id, via], at).on(track.layer));
        }
    },
};

pub(super) fn ends(track: &Track) -> [Point; 2] {
    match track.shape {
        TrackShape::Line { start, end } => [start, end],
        TrackShape::Arc(arc) => [arc.start, arc.end],
    }
}

/// Whether any track on the same layer reaches the middle, which joins the others too.
fn has_centred_track(scene: &Scene, id: ItemId, via: &Via, track: &Track) -> bool {
    let joined = scene.joined_to(id).into_iter().filter_map(|other| scene.item(other));
    joined
        .into_iter()
        .any(|other| matches!(other, Item::Track(t) if t.layer == track.layer && ends(t).contains(&via.at)))
}
