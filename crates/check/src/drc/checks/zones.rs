//! Zones against each other, and texts that are cut out of them.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_copper_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::{LayerId, NetId, Zone};
use ecad_rules::shape::{Outline, Part};
use ecad_rules::{Constraint, Item, ItemId};

use super::super::scene::Entry;
use super::copper::least_gap;
use super::{Check, Finding, Kind, Limit, Scene, Subject, item_of, items, too_near};

pub(super) const PAIRS: Check = Check {
    kinds: &[Kind::Clearance, Kind::Short, Kind::ZonesIntersect],
    subjects: |scene| {
        let zones = scene.zones.iter().filter(|(_, zone)| !zone.teardrop);
        zones.map(|(id, _)| Subject::Item(*id)).collect()
    },
    reach: |scene| scene.rules.largest(Constraint::Clearance),
    run: |scene, subject, out| {
        if let Some((id, item @ Item::Zone(zone, _))) = item_of(scene, subject) {
            same_net(scene, id, zone, out);
            other_nets(scene, id, (item, zone), out);
        }
    },
};

pub(super) const CUT_OUT_TEXTS: Check = Check {
    kinds: &[Kind::Clearance, Kind::Short],
    subjects: |scene| {
        items(scene, |scene, item| {
            matches!(item, Item::Text(t, _) if t.knockout && t.visible) && item.has_copper(scene.board)
        })
    },
    reach: |scene| scene.rules.largest(Constraint::Clearance),
    run: |scene, subject, out| {
        if let Some((id, item @ Item::Text(text, _))) = item_of(scene, subject) {
            cut_out_text(scene, id, item, text.layer, out);
        }
    },
};

/// Which of two zones of a net is filled where they overlap is only clear from their priorities.
fn same_net(scene: &Scene, id: ItemId, zone: &Zone, out: &mut Vec<Finding>) {
    let copper = scene.copper().0;
    let mut own = None;
    for (other, with) in &scene.zones {
        let layers = ecad_model::LayerSet(zone.layers.0 & with.layers.0 & copper);
        let is_rival = with.net == zone.net && with.priority == zone.priority && !with.teardrop;
        let Some(layer) = layers.iter().next().filter(|_| *other > id && is_rival) else {
            continue;
        };
        let own = own.get_or_insert_with(|| edge_of(zone));
        if let Some(near) = own.nearest(&edge_of(with), 1.0) {
            out.push(Finding::new(Kind::ZonesIntersect, [id, *other], near.from).on(layer));
        }
    }
}

fn edge_of(zone: &Zone) -> Outline {
    Outline::new(vec![Part::area(zone.outline.clone(), 0.0)])
}

fn other_nets(scene: &Scene, id: ItemId, (item, zone): (Item, &Zone), out: &mut Vec<Finding>) {
    let mut done = HashSet::new();
    for layer in zone.layers.iter().filter(|&l| scene.copper().contains(l)) {
        let fills = scene.fills(layer);
        let Some(own) = fills.of(id) else { continue };
        for Entry { id: other, outline } in fills.near(&own.bounds, scene.rules.largest(Constraint::Clearance)) {
            let Some(with @ Item::Zone(rival, _)) = scene.item(*other) else {
                continue;
            };
            if *other <= id || rival.net == zone.net || rival.teardrop {
                continue;
            }
            let asked = scene.rules.ask(Constraint::Clearance, item, Some(with), Some(layer));
            // Fills are computed, so KiCad gives them none of the slack that drawn things have.
            let limit = least_gap(&asked).map(|_| (asked.least() as f64 - 0.5).max(0.5));
            let near = limit.and_then(|limit| own.nearest(outline, limit));
            let near = near.map(|near| match near.distance > 0.0 {
                true => (Kind::Clearance, near),
                false => (Kind::Short, near),
            });
            if let Some((kind, near)) = near.filter(|(kind, _)| done.insert((*other, *kind))) {
                let finding = Finding::new(kind, [id, *other], near.from).on(layer);
                out.push(
                    finding
                        .because(&asked)
                        .measured(Limit::AtLeast(asked.least()), near.distance),
                );
            }
        }
    }
}

/// The text has the net of the zone it is cut out of, so it may not come near a zone of another.
fn cut_out_text(scene: &Scene, id: ItemId, text: Item, layer: LayerId, out: &mut Vec<Finding>) {
    let own = scene.rules.outline(text, layer);
    let near = scene.fills(layer).near(&own.bounds, (PAIRS.reach)(scene));
    let mut zones: Vec<&Entry> = near.collect();
    zones.sort_by_key(|entry| entry.id);
    let mut inherited: Option<NetId> = None;
    for Entry { id: other, outline } in zones {
        let Some(with @ Item::Zone(zone, _)) = scene.item(*other) else {
            continue;
        };
        if inherited.is_none() && own.touches(outline) {
            inherited = Some(zone.net);
        }
        if inherited == Some(zone.net) {
            continue;
        }
        let asked = scene.rules.ask(Constraint::Clearance, text, Some(with), Some(layer));
        let Some(near) = own.nearest(outline, too_near(asked.least())) else {
            continue;
        };
        let is_short = near.distance <= 0.0 && inherited.is_some();
        let kind = if is_short { Kind::Short } else { Kind::Clearance };
        let finding = Finding::new(kind, [id, *other], near.from).on(layer).because(&asked);
        out.push(finding.measured(Limit::AtLeast(asked.least()), near.distance));
    }
}
