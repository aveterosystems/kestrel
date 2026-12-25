//! Distances that rules ask for between any two things, whatever their nets and layers.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_physical_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::{LayerId, Nm, Side};
use ecad_rules::shape::Outline;
use ecad_rules::{Constraint, Item, ItemId};

use super::super::scene::{Entry, hole_of};
use super::{Check, Finding, Kind, Limit, Scene, item_of, items};

pub(super) const BETWEEN: Check = Check {
    kinds: &[Kind::Clearance, Kind::HoleClearance],
    subjects: |scene| match is_asked(scene) {
        true => items(scene, |_, item| !matches!(item, Item::Zone(..))),
        false => Vec::new(),
    },
    reach,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let mut done = HashSet::new();
        for (layer, outline, others) in around(scene, id, item) {
            for entry in others {
                if done.contains(&entry.id) {
                    continue;
                }
                let Some(other) = scene.item(entry.id) else { continue };
                let pair = Pair {
                    layer,
                    ids: [id, entry.id],
                    items: [item, other],
                    outlines: [outline, &entry.outline],
                };
                if let Some(finding) = pair.check(scene) {
                    out.push(finding);
                    done.insert(entry.id);
                }
            }
        }
    },
};

fn is_asked(scene: &Scene) -> bool {
    let constraints = [Constraint::PhysicalClearance, Constraint::PhysicalHoleClearance];
    constraints.iter().any(|&constraint| scene.rules.has_custom(constraint))
}

fn reach(scene: &Scene) -> Nm {
    let largest = |constraint| scene.rules.largest(constraint);
    largest(Constraint::PhysicalClearance).max(largest(Constraint::PhysicalHoleClearance) + scene.overhang)
}

/// What an item looks like on a layer, and what is near it there.
type Around<'s> = (LayerId, &'s Outline, Vec<&'s Entry>);

fn around<'s>(scene: &'s Scene, id: ItemId, item: Item) -> Vec<Around<'s>> {
    let reach = reach(scene);
    if let Item::Footprint(footprint) = item {
        let layer = item.layers(scene.board).iter().next();
        let courtyards = &scene.courtyards[usize::from(footprint.side == Side::Bottom)];
        let own = layer.zip(courtyards.of(id));
        let near = own.map(|(layer, outline)| {
            let others = courtyards.near(&outline.bounds, reach).filter(|entry| entry.id > id);
            let through = through_all(scene, outline).filter(|entry| entry.id.footprint() != id.footprint());
            (layer, outline, others.chain(through).collect())
        });
        return near.into_iter().collect();
    }
    let layers = item.layers(scene.board).iter();
    let near = layers.filter_map(|layer| {
        let index = scene.known_layer(layer)?;
        let outline = index.of(id)?;
        let own = index.near(&outline.bounds, reach).filter(|entry| entry.id > id);
        let fills = scene.fills(layer).near(&outline.bounds, reach);
        // Holes and the edge of the board go through layers that they are not on.
        let through = through_all(scene, outline).filter(|entry| entry.id != id && index.of(entry.id).is_none());
        Some((layer, outline, own.chain(fills).chain(through).collect()))
    });
    near.collect()
}

fn through_all<'s>(scene: &'s Scene, outline: &Outline) -> impl Iterator<Item = &'s Entry> + use<'s> {
    let reach = reach(scene);
    let holes = scene.holes.near(&outline.bounds, reach);
    holes.chain(scene.boundary.edges.near(&outline.bounds, reach))
}

struct Pair<'a> {
    layer: LayerId,
    ids: [ItemId; 2],
    items: [Item<'a>; 2],
    outlines: [&'a Outline; 2],
}

impl Pair<'_> {
    fn check(&self, scene: &Scene) -> Option<Finding> {
        let [a, b] = self.outlines;
        self.compare(scene, Constraint::PhysicalClearance, Kind::Clearance, a, b)
            .or_else(|| {
                self.compare(
                    scene,
                    Constraint::PhysicalHoleClearance,
                    Kind::HoleClearance,
                    &*hole_of(self.items[0])?,
                    b,
                )
            })
            .or_else(|| {
                self.compare(
                    scene,
                    Constraint::PhysicalHoleClearance,
                    Kind::HoleClearance,
                    &*hole_of(self.items[1])?,
                    a,
                )
            })
    }

    fn compare(&self, scene: &Scene, constraint: Constraint, kind: Kind, a: &Outline, b: &Outline) -> Option<Finding> {
        let [first, second] = self.items;
        let asked = scene.rules.ask(constraint, first, Some(second), Some(self.layer));
        let near = a.nearest(b, asked.least() as f64)?;
        let finding = Finding::new(kind, self.ids, near.from).on(self.layer).because(&asked);
        Some(finding.measured(Limit::AtLeast(asked.least()), near.distance))
    }
}
