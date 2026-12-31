//! What a part takes for itself on each side of the board.

use ecad_model::*;
use ecad_rules::{Constraint, Item, Rules, shape};

use super::Pose;
use super::cover::cover;
use super::ground::{SIDES, on_sides};

/// The room round the pads of a part that has no courtyard.
pub(super) const MARGIN: Nm = 250_000;

/// A pad with its hole: what it covers, and how far other copper keeps from it.
struct Copper {
    around: Rect,
    net: NetId,
    gap: Nm,
    sides: [bool; 2],
}

/// Adds what a part takes, where it is on the board.
pub(super) fn add_part(pose: &mut Pose, nets: &mut [Vec<NetId>; 2], rules: &Rules, part: u32) {
    let board = rules.board();
    let f = &board.footprints[part as usize];
    let pads: Vec<Copper> = f.pads.iter().filter_map(|pad| copper(rules, f, pad)).collect();
    let edge_gap = rules.largest(Constraint::EdgeClearance).min(5 * MARGIN);
    pose.pins.extend(f.pads.iter().map(|pad| f.place.apply(pad.at)));
    pose.on_board.extend(pads.iter().map(|pad| pad.around.grown(edge_gap)));
    for side in 0..2 {
        let pads = || pads.iter().filter(|pad| pad.sides[side]);
        let mut boxes = courtyard(rules, f, side);
        if SIDES[side] == f.side {
            if boxes.is_empty() {
                boxes.push(without_courtyard(rules, part));
            }
            pose.on_board.extend(&boxes);
        }
        boxes.extend(gripped(rules, f, side, &boxes));
        for pad in pads() {
            // Half of the way between two pads is for each.
            let grown = pad.around.grown(pad.gap);
            if !boxes.iter().any(|b| b.contains(grown.min) && b.contains(grown.max)) {
                boxes.push(grown);
            }
        }
        pose.yard = boxes.iter().fold(pose.yard, |all, r| all.union(*r));
        pose.unmarked[side] = boxes.iter().fold(pose.unmarked[side], |all, r| all.union(*r));
        pose.drawn[side].extend(drawn_past(rules, f, side, pose.yard));
        for mark in super::printed::marks(rules, f, side) {
            if !boxes.iter().any(|b| b.contains(mark.min) && b.contains(mark.max)) {
                boxes.push(mark);
            }
        }
        boxes.extend(forbidden(board, f, side));
        pose.boxes[side].extend(boxes.into_iter().filter(|b| !b.is_empty()));
        pose.pads[side].extend(pads().map(|pad| pad.around));
        nets[side].extend(pads().map(|pad| pad.net));
    }
}

/// What a part without a courtyard takes on its own side: its body, and some room round its pads there.
pub(crate) fn without_courtyard(rules: &Rules, part: u32) -> Rect {
    let board = rules.board();
    let f = &board.footprints[part as usize];
    // The pen has a width on paper. On the board there is only what is printed or etched.
    let shapes = f.shapes.iter().map(|shape| {
        let is_made = board.layers.get(usize::from(shape.layer.0));
        let is_made = is_made.is_some_and(|layer| matches!(layer.kind, LayerKind::Silk | LayerKind::Copper(_)));
        let drawn = rules.outline(Item::Shape(shape, Some(f)), shape.layer).parts;
        let around = drawn.iter().fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
        around.grown(if is_made || around.is_empty() {
            0
        } else {
            -shape.width / 2
        })
    });
    let drawn = shapes.fold(Rect::EMPTY, |all, shape| all.union(shape));
    let side = SIDES.iter().position(|side| *side == f.side).unwrap_or(0);
    let pads = f.pads.iter().filter_map(|pad| copper(rules, f, pad));
    let taken = pads
        .filter(|pad| pad.sides[side])
        .fold(drawn, |all, pad| all.union(pad.around.grown(MARGIN)));
    // One that is nothing at all is still somewhere.
    if taken.is_empty() {
        Rect::around([f.place.at])
    } else {
        taken
    }
}

/// Nothing for a pad without copper or a hole.
fn copper(rules: &Rules, f: &Footprint, pad: &Pad) -> Option<Copper> {
    let looks = pad
        .looks(pad.layers)
        .flat_map(|(_, look)| shape::pad(&look, &f.place, 0));
    let parts = looks.chain(shape::hole(pad, &f.place));
    let around = parts.fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
    let half = rules.largest(Constraint::Clearance).min(2 * MARGIN) / 2;
    // One that asks for more itself has to find it even next to a pad that does not.
    let own = pad.clearance.or(f.clearance).unwrap_or(0);
    let is_on = |side: usize| pad.drill.is_some() || on_sides(rules.board(), pad.layers).any(|s| s == side);
    (!around.is_empty()).then(|| Copper {
        around,
        net: pad.net,
        gap: half.max(own - half),
        sides: [is_on(0), is_on(1)],
    })
}

fn courtyard(rules: &Rules, f: &Footprint, side: usize) -> Vec<Rect> {
    let courtyards = rules.courtyards(f);
    let parts = courtyards
        .on(SIDES[side])
        .into_iter()
        .flat_map(|outline| &outline.parts);
    let areas = parts.filter_map(|part| match &part.core {
        shape::Core::Area(area) => Some(cover(area.rings())),
        _ => None,
    });
    areas.flatten().collect()
}

/// The courtyard of a part that holds the board between its contacts, for the side that it is not drawn on.
fn gripped(rules: &Rules, f: &Footprint, side: usize, courtyard: &[Rect]) -> Vec<Rect> {
    let has_contacts = |side: usize| {
        let mut pads = f.pads.iter().filter(|pad| pad.drill.is_none());
        pads.any(|pad| on_sides(rules.board(), pad.layers).any(|s| s == side))
    };
    if SIDES[side] == f.side || !courtyard.is_empty() || !has_contacts(0) || !has_contacts(1) {
        return Vec::new();
    }
    self::courtyard(rules, f, 1 - side)
}

/// The body of a part where it is drawn larger than its courtyard. That is no fault to a rule, and a part may well be
/// under a module that stands on its connectors, so it does not count as taken.
fn drawn_past(rules: &Rules, f: &Footprint, side: usize, yard: Rect) -> Option<Rect> {
    let is_body = |shape: &&Shape| rules.board().layers[shape.layer.0 as usize].kind == LayerKind::Fab;
    let shapes = f.shapes.iter().filter(|_| SIDES[side] == f.side).filter(is_body);
    let parts = shapes.flat_map(|shape| rules.outline(Item::Shape(shape, Some(f)), shape.layer).parts);
    let body = parts.fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
    (!body.is_empty() && !(yard.contains(body.min) && yard.contains(body.max))).then_some(body)
}

/// Where the part itself lets nothing else be.
fn forbidden(board: &Board, f: &Footprint, side: usize) -> Vec<Rect> {
    let areas = f
        .zones
        .iter()
        .filter(|z| z.keepout.is_some_and(|k| k.footprints || k.pads));
    let own = areas.filter(|z| on_sides(board, z.layers).any(|s| s == side));
    own.flat_map(|z| cover(&z.outline)).collect()
}
