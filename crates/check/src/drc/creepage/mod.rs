//! How far it is along the surface of the board from copper to copper, round the edge, slots and holes.
//!
//! For every two nets the shortest way on each copper layer is looked for, if a rule asks for one.
//!
//! - `barriers`: what a way cannot cross
//! - `round`: arcs and circles of the edge
//! - `legs`: straight ways that start at copper
//! - `corners`: ways that bend at the edge
//!
//! Follows KiCad's `pcbnew/drc/drc_test_provider_creepage.cpp` and `drc_creepage_utils.cpp`, with exact places
//! where KiCad takes some that are near.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod barriers;
mod corners;
mod legs;
mod round;

use std::collections::{BTreeMap, HashSet};

use ecad_model::{LayerId, NetId, PadKind, Point, Rect};
use ecad_rules::shape::Outline;
use ecad_rules::{Answer, Constraint, Item, ItemId};
use rayon::prelude::*;

use super::checks::{Check, Subject, never_near};
use super::scene::is_flashed;
use super::{Finding, Kind, Limit, Scene};
use barriers::Barriers;
use corners::{Corners, Landing};
use legs::{Leg, shortest};

/// shortcut: every edit looks for all ways again, on boards with a rule that asks for them. Look only at the nets near
/// the edit once that feels slow.
pub(super) const CREEPAGE: Check = Check {
    kinds: &[Kind::Creepage],
    subjects: |scene| match scene.rules.has_custom(Constraint::Creepage) {
        true => vec![Subject::Board],
        false => Vec::new(),
    },
    reach: never_near,
    run: |scene, _, out| {
        let Some(barriers) = Barriers::new(scene) else { return };
        let limit = scene.rules.largest(Constraint::Creepage) as f64;
        let corners = Corners::new(&barriers, limit);
        let layers: Vec<LayerId> = scene.copper().iter().collect();
        let ways = layers.into_par_iter().flat_map(|layer| {
            let search = Search::new(scene, &barriers, &corners, layer, limit);
            (0..search.nets.len())
                .into_par_iter()
                .flat_map_iter(move |net| search.from(net))
        });
        let ways: Vec<Way> = ways.collect();
        // The same two things on several layers count once.
        let mut told = HashSet::new();
        let ways = ways.into_iter().filter(|way| told.insert(way.items));
        out.extend(ways.map(|way| {
            let finding = Finding::new(Kind::Creepage, way.items, way.from)
                .on(way.layer)
                .because(&way.asked);
            finding.measured(Limit::AtLeast(way.asked.least()), way.length)
        }));
    },
};

/// A way that is shorter than the rules ask for.
struct Way {
    layer: LayerId,
    items: [ItemId; 2],
    from: Point,
    length: f64,
    asked: Answer,
}

/// All that is needed to look for ways on one layer.
struct Search<'s, 'a> {
    scene: &'s Scene<'a>,
    barriers: &'s Barriers<'s, 'a>,
    corners: &'s Corners,
    layer: LayerId,
    limit: f64,
    nets: Vec<Copper<'s>>,
}

/// The copper of a net on a layer. All that has no net counts as one.
struct Copper<'s> {
    items: Vec<(ItemId, &'s Outline)>,
    bounds: Rect,
    landings: Vec<Landing>,
}

impl<'s, 'a> Search<'s, 'a> {
    fn new(
        scene: &'s Scene<'a>,
        barriers: &'s Barriers<'s, 'a>,
        corners: &'s Corners,
        layer: LayerId,
        limit: f64,
    ) -> Self {
        let mut nets: BTreeMap<NetId, Vec<_>> = BTreeMap::new();
        for entry in scene.layer(layer).iter().chain(scene.fills(layer).iter()) {
            if let Some(net) = net_of(scene, entry.id, layer) {
                nets.entry(net).or_default().push((entry.id, &*entry.outline));
            }
        }
        let nets = nets.into_par_iter().map(|(_, items)| Copper {
            landings: corners.landings(barriers, layer, &items, limit),
            bounds: items
                .iter()
                .fold(Rect::EMPTY, |all, (_, outline)| all.union(outline.bounds)),
            items,
        });
        Self {
            scene,
            barriers,
            corners,
            layer,
            limit,
            nets: nets.collect(),
        }
    }

    /// The shortest way from a net to each of those after it, where that is too short.
    fn from(&self, net: usize) -> Vec<Way> {
        let mut ways: Vec<Option<Way>> = self.nets.iter().map(|_| None).collect();
        self.go_straight(net, &mut ways);
        if !self.corners.is_empty() {
            self.go_round(net, &mut ways);
        }
        ways.into_iter().flatten().collect()
    }

    fn go_straight(&self, net: usize, ways: &mut [Option<Way>]) {
        let own = &self.nets[net];
        for (other, way) in self.nets.iter().zip(ways).skip(net + 1) {
            // Boxes take far less time than rules.
            let reach = |way: &Option<Way>| way.as_ref().map_or(self.limit, |way| way.length).ceil() as i64;
            let near = own.bounds.grown(reach(way));
            for (a, outline) in own.items.iter().filter(|_| near.intersects(&other.bounds)) {
                let mut around = outline.bounds.grown(reach(way));
                for (b, others) in &other.items {
                    if !around.intersects(&others.bounds) {
                        continue;
                    }
                    self.shorten(way, [*a, *b], |limit| {
                        let is_free = |leg: &Leg| self.barriers.lets_through(leg, self.layer);
                        let leg = shortest(outline, others, limit, is_free)?;
                        Some((leg.length, leg.from))
                    });
                    around = outline.bounds.grown(reach(way));
                }
            }
        }
    }

    fn go_round(&self, net: usize, ways: &mut [Option<Way>]) {
        let reached = self.corners.spread(&self.nets[net].landings, self.limit);
        for (other, way) in self.nets.iter().zip(ways).skip(net + 1) {
            for end in &other.landings {
                let Some((length, start)) = reached.to(end) else {
                    continue;
                };
                self.shorten(way, [start.item, end.item], |limit| {
                    (length < limit).then_some((length, start.leg.from))
                });
            }
        }
    }

    /// Takes a way between two items when it is shorter than the best so far and than what is asked for. `find` gets
    /// the least of both, and gives the length and the start.
    fn shorten(&self, best: &mut Option<Way>, items: [ItemId; 2], find: impl FnOnce(f64) -> Option<(f64, Point)>) {
        let [Some(a), Some(b)] = items.map(|id| self.scene.item(id)) else {
            return;
        };
        let asked = self.scene.rules.ask(Constraint::Creepage, a, Some(b), Some(self.layer));
        let limit = best
            .as_ref()
            .map_or(f64::INFINITY, |way| way.length)
            .min(asked.least() as f64);
        if limit <= 0.0 {
            return;
        }
        if let Some((length, from)) = find(limit) {
            *best = Some(Way {
                layer: self.layer,
                items,
                from,
                length,
                asked,
            });
        }
    }
}

/// The net of an item whose copper on a layer counts. Drawings in footprints do not, as they join pads on purpose.
fn net_of(scene: &Scene, id: ItemId, layer: LayerId) -> Option<NetId> {
    let item = scene.item(id)?;
    match item {
        Item::Track(_) | Item::Via(_) | Item::Zone(..) | Item::Shape(_, None) => {}
        Item::Pad(_, pad) if pad.kind != PadKind::Unplated || is_flashed(pad, layer, scene.copper()) => {}
        _ => return None,
    }
    item.net(scene.board)
}
