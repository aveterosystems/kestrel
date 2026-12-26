//! Tracks that lead to a hole on a layer where its copper is drilled out or cut away again.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_connectivity.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Board, LayerId, Point};
use ecad_rules::Item;
use ecad_rules::shape::{self, Outline};

use super::off_centre::ends;
use super::track_size::middle;
use super::{Check, Finding, Kind, item_of, items, never_near};

pub(super) const MACHINED: Check = Check {
    kinds: &[Kind::PostMachinedLayer],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Track(_))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Track(track))) = item_of(scene, subject) else {
            return;
        };
        let found = scene
            .joined_to(id)
            .into_iter()
            .find_map(|hole| Some((hole, lost_ring(scene.item(hole)?, track.layer, scene.board)?)));
        if let Some((hole, ring)) = found {
            let on_ring = |at: &Point| ring.contains(*at);
            let at = ends(track).into_iter().find(on_ring).unwrap_or(middle(track));
            out.push(Finding::new(Kind::PostMachinedLayer, [id, hole], at).on(track.layer));
        }
    },
};

/// What a via or pad would have on a layer if its copper were not taken away there. `None` when it is not.
fn lost_ring(item: Item, layer: LayerId, board: &Board) -> Option<Outline> {
    let (machining, ring) = match item {
        Item::Via(via) => (&via.machining, shape::via(via, layer)),
        Item::Pad(part, pad) => (&pad.machining, Outline::new(shape::pad(&pad.on(layer), &part.place, 0))),
        _ => return None,
    };
    board.milled(machining.as_deref(), layer)?;
    Some(ring)
}
