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
                let own = ecad_edit::body(board, ecad_edit::Item::Footprint(part));
                boxes.push(pads().fold(own, |all, pad| all.union(pad.around.grown(MARGIN))));
            }
            pose.on_board.extend(&boxes);
        }
        boxes.extend(beyond_courtyard(rules, f, side, &boxes));
        for pad in pads() {
            // Half of the way between two pads is for each.
            let grown = pad.around.grown(pad.gap);
            if !boxes.iter().any(|b| b.contains(grown.min) && b.contains(grown.max)) {
                boxes.push(grown);
            }
        }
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

/// What the courtyard leaves out of the part: a body that is drawn larger, and that on the other side of a part that
/// holds the board between its contacts.
fn beyond_courtyard(rules: &Rules, f: &Footprint, side: usize, courtyard: &[Rect]) -> Option<Rect> {
    let round = |boxes: &[Rect]| boxes.iter().fold(Rect::EMPTY, |all, r| all.union(*r));
    let has_contacts = |side: usize| {
        let mut pads = f.pads.iter().filter(|pad| pad.drill.is_none());
        pads.any(|pad| on_sides(rules.board(), pad.layers).any(|s| s == side))
    };
    let own = usize::from(SIDES[1] == f.side);
    if side != own {
        let is_gripping = courtyard.is_empty() && has_contacts(0) && has_contacts(1);
        return is_gripping.then(|| round(&self::courtyard(rules, f, own)));
    }
    let is_body = |shape: &&Shape| rules.board().layers[shape.layer.0 as usize].kind == LayerKind::Fab;
    let shapes = f.shapes.iter().filter(is_body);
    let parts = shapes.flat_map(|shape| rules.outline(Item::Shape(shape, Some(f)), shape.layer).parts);
    let body = parts.fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
    let whole = round(courtyard);
    (!body.is_empty() && !(whole.contains(body.min) && whole.contains(body.max))).then_some(body)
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
