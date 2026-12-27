//! Copper and silkscreen that are too close to the edge of the board.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_edge_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerKind, PadKind, PadUse, Point, Track, TrackShape};
use ecad_rules::shape::{self, Core, Near, Outline};
use ecad_rules::{Answer, Constraint, Item, ItemId};

use super::super::scene::Entry;
use super::track_size::middle;
use super::{Check, Finding, Kind, Limit, Scene, item_of, items, too_near};

pub(super) const EDGE: Check = Check {
    kinds: &[Kind::EdgeClearance, Kind::SilkEdge],
    subjects: |scene| items(scene, is_at_risk),
    reach: |scene| {
        let largest = |constraint| scene.rules.largest(constraint);
        largest(Constraint::EdgeClearance).max(largest(Constraint::SilkClearance))
    },
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        if let Some(outline) = copper(scene, id, item) {
            let finding = nearest(scene, id, item, &outline, Kind::EdgeClearance);
            out.extend(finding.or_else(|| off_the_board(scene, id, item)));
        }
        for layer in item.layers(scene.board).iter() {
            if scene.kind(layer) != Some(LayerKind::Silk) {
                continue;
            }
            out.extend(silk_edge(scene, id, item, &scene.rules.outline(item, layer)));
        }
    },
};

/// Something on the silkscreen that is too close to the edge or lies across it.
pub(in crate::drc) fn silk_edge(scene: &Scene, id: ItemId, item: Item, outline: &Outline) -> Option<Finding> {
    let finding = nearest(scene, id, item, outline, Kind::SilkEdge);
    finding.or_else(|| across(scene, id, item, outline))
}

/// Tracks and vias that lie wholly outside the board, or in a hole of it, are lost however far the edge is.
/// Parts out there are waiting to be placed, so their pads do not count. KiCad says nothing of either.
fn off_the_board(scene: &Scene, id: ItemId, item: Item) -> Option<Finding> {
    let places = match item {
        Item::Track(track) => match track.shape {
            TrackShape::Line { start, end } => vec![start, middle(track), end],
            TrackShape::Arc(arc) => vec![arc.start, arc.mid, arc.end],
        },
        Item::Via(via) => vec![via.at],
        _ => return None,
    };
    let is_off = |&at: &Point| scene.boundary.contains(at) == Some(false);
    let at = places[places.len() / 2];
    let finding = || Finding::new(Kind::EdgeClearance, [id], at).noting("it isn't on the board");
    places.iter().all(is_off).then(finding)
}

/// Castellated pads and edge connectors belong at the edge.
fn is_at_risk(_: &Scene, item: Item) -> bool {
    match item {
        Item::Footprint(_) => false,
        Item::Zone(zone, _) => zone.keepout.is_none(),
        Item::Text(text, _) => text.visible,
        Item::Pad(_, pad) => pad.kind != PadKind::Edge && pad.used_as != PadUse::Castellated,
        _ => true,
    }
}

/// The copper of an item on all of its layers together, as the edge goes through every one of them.
fn copper(scene: &Scene, id: ItemId, item: Item) -> Option<Outline> {
    let on = ecad_model::LayerSet(item.layers(scene.board).0 & scene.copper().0);
    let first = match item {
        Item::Via(v) => on.iter().find(|&l| v.pads.contains(l)),
        _ => None,
    };
    let first = first.or(on.iter().next())?;
    let parts = |l| match item {
        Item::Zone(..) => scene.fills(l).of(id).map_or_else(Vec::new, |fill| fill.parts.clone()),
        _ => scene.rules.outline(item, l).parts,
    };
    let is_alike = match item {
        Item::Zone(..) => false,
        Item::Via(v) => v.others.is_empty() && v.machining.is_none(),
        Item::Pad(_, p) => p.others.is_empty() && p.machining.is_none(),
        _ => true,
    };
    Some(Outline::new(if is_alike {
        parts(first)
    } else {
        on.iter().flat_map(parts).collect()
    }))
}

/// The edge that is nearest to an item of those that are too close to it.
fn nearest(scene: &Scene, id: ItemId, item: Item, outline: &Outline, kind: Kind) -> Option<Finding> {
    let constraint = match kind {
        Kind::EdgeClearance => Constraint::EdgeClearance,
        _ => Constraint::SilkClearance,
    };
    let mut worst: Option<(ItemId, Answer, Near)> = None;
    for Entry {
        id: other,
        outline: edge,
    } in scene
        .boundary
        .edges
        .near(&outline.bounds, scene.rules.largest(constraint).max(1))
    {
        let Some(with) = scene.item(*other).filter(|_| *other != id) else {
            continue;
        };
        let asked = scene.rules.ask(constraint, with, Some(item), None);
        if asked.least() < 0 {
            continue;
        }
        let limit = worst.map_or(f64::INFINITY, |(.., near)| near.distance);
        if let Some(near) = outline.nearest(edge, too_near(asked.least()).min(limit)) {
            let is_in_castellation = matches!(item, Item::Track(t) if ends_in_castellation(scene, t, near.to));
            if !is_in_castellation {
                worst = Some((*other, asked, near));
            }
        }
    }
    let (other, asked, near) = worst?;
    let finding = Finding::new(kind, [id, other], near.to).because(&asked);
    Some(finding.measured(Limit::AtLeast(asked.least()), near.distance))
}

/// The edge runs through the hole of a castellated pad, and tracks go there.
fn ends_in_castellation(scene: &Scene, track: &Track, at: Point) -> bool {
    let place = ecad_model::Rect::around([at]);
    let mut near = scene.layer(track.layer).near(&place, 0);
    near.any(|entry| match scene.item(entry.id) {
        Some(Item::Pad(f, p)) if p.used_as == PadUse::Castellated => {
            let hole = shape::hole(p, &f.place).into_iter().collect();
            Outline::new(hole).contains(at)
        }
        _ => false,
    })
}

/// Text can lie across the edge without any of its strokes touching it.
fn across(scene: &Scene, id: ItemId, item: Item, outline: &Outline) -> Option<Finding> {
    let mut sides = outline.parts.iter().filter_map(|part| {
        let bounds = part.bounds();
        let middle = Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2);
        let at = match part.core {
            Core::Point(p) => p,
            _ => middle,
        };
        scene.boundary.contains(at)
    });
    let first = sides.next()?;
    if sides.all(|side| side == first) {
        return None;
    }
    let edges = scene.boundary.edges.near(&outline.bounds, 0);
    let (other, near) = edges
        .filter_map(|e: &Entry| Some((e.id, outline.nearest(&e.outline, f64::MAX)?)))
        .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))?;
    let asked = scene
        .rules
        .ask(Constraint::SilkClearance, scene.item(other)?, Some(item), None);
    let finding = Finding::new(Kind::SilkEdge, [id, other], near.to).because(&asked);
    Some(finding.measured(Limit::AtLeast(asked.least()), 0.0))
}
