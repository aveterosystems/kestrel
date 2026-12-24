//! Whether items are in areas, by their exact shapes.
//!
//! Ported from KiCad's `pcbnew/pcbexpr_functions.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, LayerId, LayerSet, Side};

use super::Question;
use crate::facts::AreaFacts;
use crate::shape::{self, Outline};
use crate::{Constraint, Item};

/// The shape of an item for courtyards. Zones count with their outline, as rules decide what is
/// filled.
pub(super) fn whole_shape(item: Item, question: &Question) -> Outline {
    let facts = question.facts;
    let own = item.layers(&facts.board).iter().next();
    let layer = match item {
        Item::Track(_) | Item::Shape(..) | Item::Text(..) => own,
        _ => question.layer.or(own),
    };
    match item {
        Item::Zone(z, _) => Outline::new(vec![shape::Part::area(z.outline.clone(), 0.0)]),
        Item::Footprint(f) => {
            let pads = f.pads.iter().flat_map(|p| shape::pad(p, &f.place, 0));
            let drawings = f.shapes.iter().flat_map(|s| shape::drawing(s, &f.place));
            Outline::new(pads.chain(drawings).collect())
        }
        _ => facts.outline(item, layer.unwrap_or(LayerId(0))),
    }
}

/// Whether an item is in an area, where a zone counts with what is filled.
pub(crate) fn meets_keepout(item: Item, area: &AreaFacts, question: &Question) -> bool {
    meets_area(item, area, question, true)
}

/// Ported from `doIntersectsAreaFunc` and `collidesWithArea`.
pub(super) fn meets_area(item: Item, area: &AreaFacts, question: &Question, for_keepout: bool) -> bool {
    let facts = question.facts;
    let mut on = area.zone.layers;
    if question.constraint == Constraint::SilkClearance
        && let Some(layer) = question.layer
        && facts.has_silk_of(on, layer)
    {
        // Silkscreen is checked against the layers under it, which the area need not name.
        on.insert(layer);
    }
    let common = LayerSet(on.0 & item.layers(&facts.board).0);
    if common == LayerSet::default() {
        return false;
    }
    let tested: LayerSet = question.layer.map_or(common, |l| std::iter::once(l).collect());
    tested.iter().any(|layer| match item {
        Item::PadHole(..) => area.shrunk.touches(&facts.outline(item, layer)),
        Item::ViaHole(_) => common.contains(layer) && area.shrunk.touches(&facts.outline(item, layer)),
        Item::Footprint(f) => courtyard_meets(f, area, on, question),
        Item::Zone(z, _) if !for_keepout => area
            .shrunk
            .touches(&Outline::new(vec![shape::Part::area(z.outline.clone(), 0.0)])),
        Item::Zone(..) => area.shrunk.touches(&facts.outline(item, layer)),
        _ => on.contains(layer) && area.shrunk.touches(&facts.outline(item, layer)),
    })
}

fn courtyard_meets(f: &Footprint, area: &AreaFacts, on: LayerSet, question: &Question) -> bool {
    let facts = question.facts;
    let courtyards = facts.courtyards(f);
    if !courtyards.faults.is_empty() {
        return false;
    }
    let sides = [(Side::Top, &courtyards.top), (Side::Bottom, &courtyards.bottom)];
    sides.into_iter().any(|(side, courtyard)| {
        let reached = on.iter().any(|l| facts.side_of(l) == side);
        reached && courtyard.as_ref().is_some_and(|c| area.shrunk.touches(c))
    })
}

pub(super) fn is_enclosed(item: Item, area: &AreaFacts, question: &Question) -> bool {
    let facts = question.facts;
    let own = item.layers(&facts.board);
    if !matches!(item, Item::Footprint(_)) && own.0 & area.zone.layers.0 == 0 {
        return false;
    }
    let shape = whole_shape(item, question);
    !shape.is_empty() && shape.parts.iter().all(|part| part.is_inside(&area.outline))
}
