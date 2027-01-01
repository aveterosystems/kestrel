//! Pads that too few spokes join to their zone.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_zone_connections.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_connect::ItemId as Joined;
use ecad_model::{Footprint, LayerId, NetId, Nm, Pad, PadJoin, Point, Rect, ShapeKind, TrackShape, Zone};
use ecad_rules::shape::{self, Area, Core, Outline, Side, crossing};
use ecad_rules::{Constraint, Item, ItemId};

use super::super::polygon;
use super::super::scene::is_flashed;
use super::{Check, Finding, Kind, Limit, Scene, Subject, item_of, items, position};

pub(super) const STARVED: Check = Check {
    kinds: &[Kind::StarvedThermal],
    subjects: |scene| {
        let pads = items(scene, |_, item| matches!(item, Item::Pad(_, p) if p.net != NetId::NONE));
        let joined = pads.into_iter().filter_map(|subject| {
            let (id, item) = item_of(scene, subject)?;
            Some(Subject::Joined(id, item.net(scene.board)?))
        });
        joined.collect()
    },
    reach: |scene| scene.rules.largest(Constraint::SpokeGap),
    run: |scene, subject, out| {
        let Some((id, Item::Pad(footprint, pad))) = item_of(scene, subject) else {
            return;
        };
        for layer in scene.copper().iter().filter(|&l| is_flashed(pad, l, scene.copper())) {
            let bounds = Outline::new(shape::pad(&pad.on(layer), &footprint.place, 0)).bounds;
            for (n, zone) in scene.board.zones.iter().enumerate() {
                let is_filled = zone.layers.contains(layer) && zone.keepout.is_none() && !zone.teardrop;
                let around = Rect::around(zone.outline.iter().flatten().copied());
                if is_filled && zone.net == pad.net && around.intersects(&bounds) {
                    let place = Place {
                        pad: (footprint, pad),
                        id,
                        zone,
                        zone_id: n,
                        layer,
                    };
                    out.extend(place.starved(scene));
                }
            }
        }
    },
};

/// How far short of halfway across the gap the spokes are counted.
const SHORT: Nm = 1_000;

/// A pad in a zone on one layer.
struct Place<'a> {
    pad: (&'a Footprint, &'a Pad),
    id: ItemId,
    zone: &'a Zone,
    zone_id: usize,
    layer: LayerId,
}

/// Spokes that lead to copper, and those that lead to a piece that joins nothing else.
#[derive(Default)]
struct Spokes {
    joined: usize,
    useless: usize,
}

impl Place<'_> {
    fn starved(&self, scene: &Scene) -> Option<Finding> {
        let (footprint, pad) = self.pad;
        if scene.rules.join(footprint, pad, self.zone, self.layer).0 != PadJoin::Spokes {
            return None;
        }
        let (a, b) = (Item::Pad(footprint, pad), Some(Item::Zone(self.zone, None)));
        let asked = scene.rules.ask(Constraint::MinimumSpokes, a, b, Some(self.layer));
        if asked.least() <= 0 {
            return None;
        }
        let gap = scene.rules.ask(Constraint::SpokeGap, a, b, Some(self.layer)).least();
        // Halfway across the gap there is nothing but spokes. Between pins of a chip the next one's may run right along
        // that line, and a little short of it they don't.
        let halfway = Outline::new(shape::pad(
            &pad.on(self.layer),
            &footprint.place,
            (gap / 2 - SHORT).max(0),
        ));
        let around = Area::new(polygon::union([&halfway]).into_iter().take(1).collect());
        let spokes = self.spokes(scene, &around);
        let least = asked.least() as usize;
        if (spokes.joined == 0 && spokes.useless == 0) || spokes.joined >= least {
            return None;
        }
        let drawn = self.drawn_spokes(scene, &around);
        let found = match spokes.joined + drawn {
            // Whether the piece is joined to anything is for the check of isolated copper.
            0 => spokes.useless,
            found => found,
        };
        (found < least).then(|| {
            Finding::new(
                Kind::StarvedThermal,
                [self.id, ItemId::Zone(self.zone_id as u32)],
                position(a),
            )
            .on(self.layer)
            .because(&asked)
            .measured(Limit::AtLeast(asked.least()), found as f64)
        })
    }

    /// The filled pieces on this layer, with their places in the list of the zone.
    fn pieces<'a>(&'a self, scene: &'a Scene) -> impl Iterator<Item = (usize, &'a Area)> {
        let outline = scene.fills(self.layer).of(ItemId::Zone(self.zone_id as u32));
        let areas = outline.into_iter().flat_map(|outline| &outline.parts);
        let fills = self.zone.fills.iter().enumerate();
        let on_layer = fills.filter(|(_, f)| f.layer == self.layer).map(|(n, _)| n);
        on_layer.zip(areas).filter_map(|(n, part)| match &part.core {
            Core::Area(area) => Some((n, &**area)),
            _ => None,
        })
    }

    fn spokes(&self, scene: &Scene, around: &Area) -> Spokes {
        let mut spokes = Spokes::default();
        let bounds = around.bounds();
        for (n, piece) in self.pieces(scene) {
            let mut crossings: Vec<Point> = Vec::new();
            piece.visit(
                |r| r.intersects(&bounds),
                |_, &side| crossings.extend(around.sides().iter().filter_map(|&with| meeting(side, with))),
            );
            crossings.sort_unstable_by_key(|p| (p.x, p.y));
            crossings.dedup();
            if crossings.len() < 2 {
                continue;
            }
            let piece = Joined::Fill {
                zone: self.zone_id,
                fill: n,
            };
            match scene.connected.joined_to(piece).len() {
                1 => spokes.useless += crossings.len() / 2,
                _ => spokes.joined += crossings.len() / 2,
            }
        }
        spokes
    }

    /// Tracks and lines from the pad into the zone, which do the work of a spoke.
    fn drawn_spokes(&self, scene: &Scene, around: &Area) -> usize {
        let is_filled = |p: Point| self.pieces(scene).any(|(_, piece)| piece.contains(p));
        let joined = scene.joined_to(self.id).into_iter().filter_map(|id| scene.item(id));
        let ends = joined.filter_map(|item| match item {
            Item::Track(t) => Some(match t.shape {
                TrackShape::Line { start, end } => [start, end],
                TrackShape::Arc(arc) => [arc.start, arc.end],
            }),
            Item::Shape(s, None) if s.layer == self.layer => match &s.kind {
                ShapeKind::Line { start, end } => Some([*start, *end]),
                ShapeKind::Arc(arc) => Some([arc.start, arc.end]),
                _ => None,
            },
            _ => None,
        });
        let leads_out = |[a, b]: &[Point; 2]| match (around.contains(*a), around.contains(*b)) {
            (true, _) => is_filled(*b),
            (false, true) => is_filled(*a),
            _ => false,
        };
        ends.filter(leads_out).count()
    }
}

/// Where two sides cross, or where an end of one is on the other. Spokes are often as wide as the
/// flat side of a pad, so their edges go through its corners. Sides on one line do not meet.
fn meeting(a: Side, b: Side) -> Option<Point> {
    let off = |p: Point, side: Side| {
        let (d, v) = (side.1 - side.0, p - side.0);
        d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128
    };
    let is_on = |p: Point, side: Side| off(p, side) == 0 && Rect::around([side.0, side.1]).contains(p);
    if off(a.0, b) == 0 && off(a.1, b) == 0 {
        return None;
    }
    let ends = [a.0, a.1].into_iter().filter(|&p| is_on(p, b));
    let mut ends = ends.chain([b.0, b.1].into_iter().filter(|&p| is_on(p, a)));
    crossing(a, b).or_else(|| ends.next())
}
