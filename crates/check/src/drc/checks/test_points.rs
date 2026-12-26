//! Whether probes can test the board: nets with no test point, and test points too close to each other or to other
//! parts. KiCad has no such checks, so all are off until switched on in the board setup.

use ecad_model::{LayerId, NetId, PadUse, Point, Side};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Item, ItemId};

use super::{Check, Finding, Kind, Limit, Scene, Subject, item_of, items, never_near, position};

pub(super) const UNTESTED: Check = Check {
    kinds: &[Kind::UntestedNet],
    subjects: |scene| {
        let nets = 1..scene.board.nets.len() as u32;
        let asked = scene.board.test_points.every_net;
        nets.filter(|_| asked).map(|n| Subject::Net(NetId(n))).collect()
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Subject::Net(net) = subject else { return };
        let pads: Vec<(ItemId, Item)> = scene
            .net(net)
            .filter(|(_, item)| matches!(item, Item::Pad(..)))
            .collect();
        let tested = pads.iter().any(|(_, item)| is_test_point(*item));
        if let [(first, item), _, ..] = pads[..]
            && !tested
        {
            let note = match scene.net_name(net) {
                "" => "A net without a name".to_owned(),
                name => name.to_owned(),
            };
            out.push(Finding::new(Kind::UntestedNet, [first], position(item)).noting(note));
        }
    },
};

pub(super) const APART: Check = Check {
    kinds: &[Kind::TestPointSpacing],
    subjects: |scene| {
        let asked = scene.board.test_points.apart;
        items(scene, |_, item| is_test_point(item))
            .into_iter()
            .filter(|_| asked)
            .collect()
    },
    reach: |scene| scene.board.test_points.spacing,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let spacing = scene.board.test_points.spacing;
        let at = position(item);
        for (side, layer) in probed_from(scene, item) {
            for other in scene.layer(layer).near(&point_box(at), spacing) {
                // The first of the two in the board's lists looks at both.
                let Some(with) = scene.item(other.id).filter(|_| other.id > id) else {
                    continue;
                };
                let apart = at.distance(position(with));
                let is_same_side = probed_from(scene, with).iter().any(|(s, _)| *s == side);
                if is_test_point(with) && is_same_side && apart < spacing as f64 {
                    let finding = Finding::new(Kind::TestPointSpacing, [id, other.id], at).on(layer);
                    out.push(finding.measured(Limit::AtLeast(spacing), apart));
                }
            }
        }
    },
};

pub(super) const CLEAR_OF_PARTS: Check = Check {
    kinds: &[Kind::TestPointNearPart],
    subjects: |scene| {
        let asked = scene.board.test_points.clear_of_parts;
        items(scene, |_, item| is_test_point(item))
            .into_iter()
            .filter(|_| asked)
            .collect()
    },
    reach: |scene| scene.board.test_points.part_distance,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Pad(part, pad))) = item_of(scene, subject) else {
            return;
        };
        let distance = scene.board.test_points.part_distance;
        let own = Outline::new(shape::pad(pad, &part.place, 0));
        for (side, layer) in probed_from(scene, item) {
            let index = &scene.courtyards[side as usize];
            let mut nearest: Option<(ItemId, shape::Near)> = None;
            for entry in index.near(&own.bounds, distance) {
                let other = scene.item(entry.id);
                let is_other_part = entry.id.footprint() != id.footprint() && !other.is_some_and(is_test_part);
                let near = own.nearest(&entry.outline, distance as f64).filter(|_| is_other_part);
                if let Some(near) = near.filter(|n| nearest.is_none_or(|(_, best)| n.distance < best.distance)) {
                    nearest = Some((entry.id, near));
                }
            }
            if let Some((other, near)) = nearest {
                let finding = Finding::new(Kind::TestPointNearPart, [id, other], near.from).on(layer);
                out.push(finding.measured(Limit::AtLeast(distance), near.distance));
            }
        }
    },
};

/// Whether an item is a pad marked as a test point.
fn is_test_point(item: Item) -> bool {
    matches!(item, Item::Pad(_, pad) if pad.used_as == PadUse::TestPoint)
}

/// A part that is only test points, which the check of their spacing looks after.
fn is_test_part(item: Item) -> bool {
    let Item::Footprint(part) = item else { return false };
    let copper = part.pads.iter().filter(|pad| !pad.number.is_empty());
    copper.clone().count() > 0 && copper.into_iter().all(|pad| pad.used_as == PadUse::TestPoint)
}

/// The sides a probe can reach a pad from, with the outer copper layer of each: 0 for the top, 1 for the bottom.
fn probed_from(scene: &Scene, item: Item) -> Vec<(u8, LayerId)> {
    let Item::Pad(_, pad) = item else { return vec![] };
    let outer = [Side::Top, Side::Bottom].map(|side| match side {
        Side::Top => scene.board.copper().next(),
        _ => scene.board.copper().last(),
    });
    let on = |layer: LayerId| pad.drill.is_some() || pad.layers.contains(layer);
    (0..2u8)
        .filter_map(|side| outer[side as usize].filter(|&l| on(l)).map(|l| (side, l)))
        .collect()
}

fn point_box(at: Point) -> ecad_model::Rect {
    ecad_model::Rect { min: at, max: at }
}
