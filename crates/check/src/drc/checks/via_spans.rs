//! Vias between layers that the maker is not asked to join. KiCad has no such check.

use ecad_model::LayerId;
use ecad_rules::Item;

use super::{Check, Finding, Kind, item_of, items, never_near};

pub(super) const VIA_SPANS: Check = Check {
    kinds: &[Kind::ViaSpan],
    subjects: |scene| {
        items(
            scene,
            |scene, item| matches!(item, Item::Via(via) if !scene.board.has_span_for(via)),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Via(via))) = item_of(scene, subject) else {
            return;
        };
        let name = |layer: LayerId| scene.board.layers.get(usize::from(layer.0)).map_or("", |l| &l.name);
        let note = format!("{} to {}", name(via.span.0), name(via.span.1));
        out.push(Finding::new(Kind::ViaSpan, vec![id], via.at).noting(note));
    },
};
