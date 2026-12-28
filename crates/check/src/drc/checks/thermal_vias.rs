//! Pads under chips that take their heat to a copper area on another layer, and have no via to it. KiCad has no such
//! check.

use ecad_model::{Footprint, NetId, Nm, Pad};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Item, is_under_part};

use super::{Check, Finding, Kind, Scene, item_of, items, position};

pub(super) const THERMAL_VIAS: Check = Check {
    kinds: &[Kind::NoThermalVias],
    // Of the pieces of a pad the first stands for all.
    subjects: |scene| {
        items(scene, |_, item| {
            let Item::Pad(part, pad) = item else { return false };
            let is_first = pieces(part, pad).next().is_some_and(|first| std::ptr::eq(first, pad));
            pad.net != NetId::NONE && is_first && is_under_part(part, pad)
        })
    },
    reach: |scene| {
        scene
            .board
            .footprints
            .iter()
            .map(|part| extent(part))
            .max()
            .unwrap_or(0)
    },
    run: |scene, subject, out| {
        let Some((id, item @ Item::Pad(part, pad))) = item_of(scene, subject) else {
            return;
        };
        let all: Vec<&Pad> = pieces(part, pad).collect();
        let leads_down = all.iter().any(|pad| has_area_below(scene, part, pad));
        if leads_down && !all.iter().any(|pad| has_hole(scene, part, pad)) {
            let note = format!("{}.{} on {}", part.reference(), pad.number, scene.net_name(pad.net));
            out.push(Finding::new(Kind::NoThermalVias, [id], position(item)).noting(note));
        }
    },
};

fn pieces<'a>(part: &'a Footprint, pad: &'a Pad) -> impl Iterator<Item = &'a Pad> {
    part.pads
        .iter()
        .filter(|other| other.number == pad.number && is_under_part(part, other))
}

/// How far apart the pieces of a pad under a part are, at most.
fn extent(part: &Footprint) -> Nm {
    let under = part.pads.iter().filter(|pad| is_under_part(part, pad));
    let bounds = ecad_model::Rect::around(under.map(|pad| pad.at));
    if bounds.is_empty() {
        return 0;
    }
    (bounds.max.x - bounds.min.x) + (bounds.max.y - bounds.min.y)
}

fn has_area_below(scene: &Scene, part: &Footprint, pad: &Pad) -> bool {
    let copper = Outline::new(shape::pad(pad, &part.place, 0));
    let others = scene.copper().iter().filter(|&layer| !pad.layers.contains(layer));
    others.into_iter().any(|layer| {
        let mut fills = scene.fills(layer).near(&copper.bounds, 0);
        fills.any(|fill| {
            matches!(scene.item(fill.id), Some(Item::Zone(zone, _)) if zone.net == pad.net)
                && fill.outline.touches(&copper)
        })
    })
}

/// Whether a via or a plated hole of its net is in the pad.
fn has_hole(scene: &Scene, part: &Footprint, pad: &Pad) -> bool {
    let copper = Outline::new(shape::pad(pad, &part.place, 0));
    scene.net(pad.net).any(|(_, item)| match item {
        Item::Via(via) => copper.contains(via.at),
        Item::Pad(other, hole) => hole.drill.is_some() && copper.contains(other.place.apply(hole.at)),
        _ => false,
    })
}
