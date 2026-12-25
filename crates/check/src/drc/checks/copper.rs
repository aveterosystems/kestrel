//! Copper that is too close to copper of another net, or to a hole.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_copper_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
//!
//! A pair of items gives one finding of each kind, on the first layer where they are too close, where
//! KiCad gives one for each layer.

use std::collections::HashSet;

use ecad_model::{LayerId, NetId, Pad, PadKind, Point, Rect, TrackShape};
use ecad_rules::shape::{self, Near, Outline};
use ecad_rules::{Answer, Constraint, Item, ItemId, Reason};

use super::super::polygon::CURVE_ERROR;
use super::super::scene::{Entry, is_flashed};
use super::net_tie::{enters_tie, is_in_tie, leads_to};
use super::{Check, Finding, Kind, Limit, Scene, item_of, items, too_near};

pub(super) const ITEMS: Check = Check {
    kinds: &[Kind::Clearance, Kind::Short, Kind::TracksCrossing, Kind::HoleClearance],
    subjects: |scene| items(scene, is_copper),
    reach: |scene| reach(scene),
    run: |scene, subject, out| {
        if let Some((id, item)) = item_of(scene, subject) {
            against_items(scene, id, item, out);
            against_zones(scene, id, item, out);
        }
    },
};

fn is_copper(scene: &Scene, item: Item) -> bool {
    match item {
        Item::Footprint(_) => false,
        // A teardrop is a part of its track.
        Item::Zone(z, _) => z.teardrop && item.has_copper(scene.board),
        Item::Text(t, _) => t.visible && item.has_copper(scene.board),
        _ => scene.copper_layers(item).0 != 0,
    }
}

fn reach(scene: &Scene) -> ecad_model::Nm {
    let largest = |constraint| scene.rules.largest(constraint);
    largest(Constraint::Clearance).max(largest(Constraint::HoleClearance) + scene.overhang)
}

/// Two items on one layer.
pub(super) struct Pair<'a> {
    pub layer: LayerId,
    pub ids: [ItemId; 2],
    pub items: [Item<'a>; 2],
    pub outlines: [&'a Outline; 2],
}

fn against_items(scene: &Scene, id: ItemId, item: Item, out: &mut Vec<Finding>) {
    if matches!(item, Item::Zone(..)) {
        return;
    }
    let mut done = HashSet::new();
    for layer in scene.copper_layers(item).iter() {
        let index = scene.layer(layer);
        let Some(own) = own_outline(scene, item, layer) else {
            continue;
        };
        for Entry { id: other, outline } in index.near(&own.bounds, reach(scene)) {
            // The first of the two in the board's lists looks at both.
            if *other <= id {
                continue;
            }
            let Some(with) = scene.item(*other) else { continue };
            let pair = Pair {
                layer,
                ids: [id, *other],
                items: [item, with],
                outlines: [&own, outline],
            };
            let mut found = Vec::new();
            check_pair(scene, &pair, &mut found);
            out.extend(found.into_iter().filter(|f| done.insert((*other, f.kind))));
        }
    }
}

/// What the item is on a layer: its copper, or its hole where it has none.
fn own_outline(scene: &Scene, item: Item, layer: LayerId) -> Option<Outline> {
    let outline = match item {
        Item::Pad(f, p) if !is_flashed(p, layer, scene.copper()) => {
            Outline::new(shape::hole(p, &f.place).into_iter().collect())
        }
        _ => scene.rules.outline(item, layer),
    };
    (!outline.is_empty()).then_some(outline)
}

fn check_pair(scene: &Scene, pair: &Pair, out: &mut Vec<Finding>) {
    let [a, b] = pair.items;
    let nets = pair.items.map(|i| i.net(scene.board));
    let both_pads = matches!((a, b), (Item::Pad(..), Item::Pad(..)));
    // Two pads without a net are different things, and other copper without one is not.
    let has_track = pair.items.iter().any(|i| matches!(i, Item::Track(_) | Item::Via(_)));
    let one_net = nets[0] == nets[1] && !both_pads;
    let has_bare_hole = pair.items.iter().any(|i| is_bare_hole(scene, *i, pair.layer));
    if nets[0] == nets[1] && ((has_track && !has_bare_hole) || nets[0] != Some(NetId::NONE)) {
        return;
    }
    if is_one_drawing(a, b) || takes_net_of(scene, a, b) || takes_net_of(scene, b, a) {
        return;
    }
    if let (Item::Pad(f, p), Item::Pad(g, q)) = (a, b)
        && std::ptr::eq(f, g)
        && !p.number.is_empty()
        && p.number == q.number
    {
        parts_of_a_pad(scene, pair, (p, q), out);
        return;
    }
    let before = out.len();
    if !one_net && !has_bare_hole {
        check_copper(scene, pair, nets, out);
    }
    let is_told = out.len() > before && !has_track;
    if !is_told {
        check_holes(scene, pair, nets, out);
    }
}

/// Shapes in one footprint are often drawn on top of each other to make one, and texts are not
/// checked against each other.
fn is_one_drawing(a: Item, b: Item) -> bool {
    match (a, b) {
        (Item::Shape(_, Some(f)), Item::Shape(_, Some(g))) => std::ptr::eq(f, g),
        (Item::Text(..), Item::Text(..)) => true,
        _ => false,
    }
}

/// An unplated hole has no copper on its walls.
fn is_bare_hole(scene: &Scene, item: Item, layer: LayerId) -> bool {
    matches!(item, Item::Pad(_, p) if p.kind == PadKind::Unplated && !is_flashed(p, layer, scene.copper()))
}

/// Whether a pad is for a pin that may be joined to anything, and is not joined to anything yet.
pub(in crate::drc) fn is_free(scene: &Scene, pad: Item) -> bool {
    let Item::Pad(_, p) = pad else { return false };
    let details = p.src.and_then(|src| scene.rules.settings().pads.get(&src));
    is_unconnected(scene, p.net) && details.is_some_and(|d| &*d.pin_type == "free")
}

/// Whether a net is one that KiCad makes up for a pin that is joined to nothing.
fn is_unconnected(scene: &Scene, net: NetId) -> bool {
    let name = scene.net_name(net);
    name.rsplit('/').next().is_some_and(|n| n.starts_with("unconnected-("))
}

/// Whether `pad` is a pin that is free to be joined to anything, and has taken the net of `track`.
fn takes_net_of(scene: &Scene, pad: Item, track: Item) -> bool {
    let (Item::Pad(f, p), Item::Track(_) | Item::Via(_)) = (pad, track) else {
        return false;
    };
    if !is_free(scene, pad) {
        return false;
    }
    let copper = Outline::new(shape::pad(p, &f.place, 0));
    let layers = scene.copper_layers(pad);
    let touching = layers.iter().flat_map(|l| {
        let near = scene.layer(l).near(&copper.bounds, 0);
        near.filter(|e| matches!(e.id, ItemId::Track(_) | ItemId::Via(_)) && e.outline.touches(&copper))
    });
    let first = touching.map(|e| e.id).min().and_then(|id| scene.item(id));
    first.is_some_and(|first| first.net(scene.board) == track.net(scene.board))
}

/// Pads with one number are one pad, so they need one net.
fn parts_of_a_pad(scene: &Scene, pair: &Pair, (p, q): (&Pad, &Pad), out: &mut Vec<Finding>) {
    let differ = p.net != q.net && p.net != NetId::NONE && q.net != NetId::NONE;
    if differ && !(is_unconnected(scene, p.net) && is_unconnected(scene, q.net)) {
        let at = pair.items[1].placement().apply(q.at);
        out.push(
            Finding::new(Kind::Short, pair.ids, at)
                .on(pair.layer)
                .noting(names(scene, [Some(p.net), Some(q.net)])),
        );
    }
}

fn names(scene: &Scene, nets: [Option<NetId>; 2]) -> String {
    let [a, b] = nets.map(|net| match net {
        Some(net) if net != NetId::NONE => scene.net_name(net).to_owned(),
        _ => "no net".to_owned(),
    });
    format!("{a} and {b}")
}

fn check_copper(scene: &Scene, pair: &Pair, nets: [Option<NetId>; 2], out: &mut Vec<Finding>) {
    let ([a, b], layer) = (pair.items, pair.layer);
    let asked = scene.rules.ask(Constraint::Clearance, a, Some(b), Some(layer));
    let near = least_gap(&asked).and_then(|gap| pair.outlines[0].nearest(pair.outlines[1], gap));
    let Some(near) = near.filter(|near| !enters_tie(pair, nets, near)) else {
        return;
    };
    let kind = kind_of_contact(pair, nets, &near);
    let finding = Finding::new(kind, pair.ids, near.to).on(layer).because(&asked);
    out.push(match kind {
        Kind::Clearance => finding.measured(Limit::AtLeast(asked.least()), near.distance),
        _ => finding.noting(names(scene, nets)),
    });
}

/// How near copper of two nets may not come. Where no distance is asked for it may still not touch,
/// unless a net tie or a rule for less than nothing lets it, as KiCad's manual has it. KiCad itself says
/// nothing then.
pub(super) fn least_gap(asked: &Answer) -> Option<f64> {
    let may_touch = asked.reason == Reason::NetTie || asked.min.is_none_or(|min| min < 0);
    (!may_touch).then(|| too_near(asked.least()))
}

fn kind_of_contact(pair: &Pair, nets: [Option<NetId>; 2], near: &Near) -> Kind {
    if near.distance > 0.0 || nets.contains(&None) {
        return Kind::Clearance;
    }
    if let [Item::Track(a), Item::Track(b)] = pair.items
        && let (TrackShape::Line { start: a, end: b }, TrackShape::Line { start: c, end: d }) = (a.shape, b.shape)
        && shape::crossing((a, b), (c, d)).is_some()
    {
        return Kind::TracksCrossing;
    }
    // Pads without a net are not joined to anything by touching.
    let is_pads = pair.items.iter().all(|i| matches!(i, Item::Pad(..)));
    match is_pads && nets.contains(&Some(NetId::NONE)) {
        true => Kind::Clearance,
        false => Kind::Short,
    }
}

fn check_holes(scene: &Scene, pair: &Pair, nets: [Option<NetId>; 2], out: &mut Vec<Finding>) {
    for (copper, drilled) in [(0, 1), (1, 0)] {
        let Some(hole) = hole_on(scene, pair.items[drilled], pair.layer) else {
            continue;
        };
        if is_bare_hole(scene, pair.items[copper], pair.layer) || is_unflashed(scene, pair, copper) {
            continue;
        }
        let Rect { min, max } = hole.bounds;
        let centre = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
        if nets[drilled].is_some_and(|net| is_in_tie(net, pair.layer, centre, pair.items[copper])) {
            continue;
        }
        let (a, b) = (pair.items[drilled], Some(pair.items[copper]));
        let asked = scene.rules.ask(Constraint::HoleClearance, a, b, Some(pair.layer));
        let is_pad = |n: usize| matches!(pair.items[n], Item::Pad(..));
        if is_pad(copper) && asked.least() <= 0 {
            continue;
        }
        // Copper may not be in a hole even where no distance is asked for.
        if let Some(near) = pair.outlines[copper].nearest(&hole, too_near(asked.least())) {
            let ids = [pair.ids[copper], pair.ids[drilled]];
            let finding = Finding::new(Kind::HoleClearance, ids, near.to)
                .on(pair.layer)
                .because(&asked);
            out.push(finding.measured(Limit::AtLeast(asked.least()), near.distance));
            return;
        }
    }
}

/// A pad whose hole is all there is of it on a layer has nothing that could be too close to a hole.
fn is_unflashed(scene: &Scene, pair: &Pair, n: usize) -> bool {
    match (pair.items[n], pair.items[1 - n]) {
        (Item::Pad(_, p), Item::Pad(..)) => !is_flashed(p, pair.layer, scene.copper()),
        _ => false,
    }
}

fn hole_on(scene: &Scene, item: Item, layer: LayerId) -> Option<Outline> {
    let hole = match item {
        Item::Pad(f, p) => shape::hole(p, &f.place)?,
        Item::Via(v) if item.layers(scene.board).contains(layer) => {
            shape::Part::new(shape::Core::Point(v.at), v.drill as f64 / 2.0)
        }
        _ => return None,
    };
    Some(Outline::new(vec![hole]))
}

/// Holes are looked at on every layer. KiCad leaves out layers that the pad of a bare hole does not
/// name, but the drill goes through them all the same.
fn against_zones(scene: &Scene, id: ItemId, item: Item, out: &mut Vec<Finding>) {
    if matches!(item, Item::Text(t, _) if t.knockout) {
        return;
    }
    let net = item.net(scene.board);
    let mut done = HashSet::new();
    for layer in scene.copper_layers(item).iter() {
        let Some(own) = own_outline(scene, item, layer) else {
            continue;
        };
        for Entry { id: other, outline } in scene.fills(layer).near(&own.bounds, reach(scene)) {
            let Some(with @ Item::Zone(zone, _)) = scene.item(*other) else {
                continue;
            };
            let one_net = zone.net != NetId::NONE && (net == Some(zone.net) || leads_to(zone.net, layer, item, &own));
            let is_pair_of_teardrops = matches!(item, Item::Zone(..)) && zone.teardrop && *other <= id;
            if one_net || is_pair_of_teardrops || *other == id {
                continue;
            }
            let pair = Pair {
                layer,
                ids: [id, *other],
                items: [item, with],
                outlines: [&own, outline],
            };
            let mut found = Vec::new();
            check_fill(scene, &pair, &mut found);
            out.extend(found.into_iter().filter(|f| done.insert((*other, f.kind))));
        }
    }
}

fn check_fill(scene: &Scene, pair: &Pair, out: &mut Vec<Finding>) {
    let [item, zone] = pair.items;
    let ask = |constraint| scene.rules.ask(constraint, item, Some(zone), Some(pair.layer));
    let is_bare = is_bare_hole(scene, item, pair.layer);
    if !is_bare {
        let asked = ask(Constraint::Clearance);
        // Copper without a net may touch more of the same where no distance is asked for.
        let is_one = item.net(scene.board) == zone.net(scene.board);
        let gap = least_gap(&asked).filter(|_| !is_one || asked.least() > 0);
        let near = gap.and_then(|gap| pair.outlines[0].nearest(pair.outlines[1], gap));
        out.extend(near.map(|near| {
            let nets = pair.items.map(|i| i.net(scene.board));
            let is_joined = near.distance <= 0.0 && !nets.contains(&None) && !is_one;
            let kind = if is_joined { Kind::Short } else { Kind::Clearance };
            let finding = Finding::new(kind, pair.ids, near.from).on(pair.layer).because(&asked);
            match kind {
                Kind::Short => finding.noting(names(scene, nets)),
                _ => finding.measured(Limit::AtLeast(asked.least()), near.distance),
            }
        }));
    }
    let asked = ask(Constraint::HoleClearance);
    let hole = hole_on(scene, item, pair.layer).and_then(|hole| match asked.min {
        Some(1..) => Some(hole),
        // Right up to the wall is allowed then, and the curves of a fill are only so exact.
        Some(0) | None if is_bare => Some(hole.grown(-CURVE_ERROR)),
        _ => None,
    });
    let near = hole.and_then(|hole| hole.nearest(pair.outlines[1], too_near(asked.least())));
    out.extend(near.map(|near| {
        let finding = Finding::new(Kind::HoleClearance, pair.ids, near.from).on(pair.layer);
        finding
            .because(&asked)
            .measured(Limit::AtLeast(asked.least()), near.distance)
    }));
}
