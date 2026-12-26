//! Moving a corner or an end of a wire by itself.

use std::collections::BTreeSet;

use ecad_model::Point;

use super::drag::{Corners, Hanging};
use super::index::Wiring;
use crate::schematic::contacts::{Kind, is_inside};
use crate::schematic::item::Picked;
use crate::schematic::work::Work;

/// Moves every end of a wire at a place somewhere else, so that wires that are joined there stay so. They come off a
/// pin or a bus entry. Their other ends stay, at whatever angle the wires are then, as in KiCad and Altium.
pub(in crate::schematic) fn drag_corner(work: &mut Work, from: Point, to: Point) {
    if from == to {
        return;
    }
    bend_where_held(work, from);
    let mut after = work.clone();
    let before = Wiring::on(work);
    let mut hanging = Hanging::default();
    let mut left = vec![];
    let mut holds = before.through(from).iter().any(|&n| is_inside(before.wire(n), from));
    for contact in before.contacts.at(from) {
        let is_locked = before.work.locked.contains(&contact.src);
        match contact.kind {
            Kind::End { last, .. } if !is_locked => hanging.pull(&before, contact.src, last, to),
            Kind::Label { .. } | Kind::Junction if !is_locked => left.push(contact.src),
            _ => holds = true,
        }
    }
    // Labels and dots stay with what does.
    if !holds {
        hanging.along.extend(left.into_iter().map(|src| (src, to - from)));
    }
    let places = BTreeSet::from([from, to]);
    hanging.lay(&before, &mut after, &Picked::default(), places, Corners::Free);
    *work = after;
}

/// Breaks the wires that end at a place wherever something else is joined to them on the way, so that it stays joined.
fn bend_where_held(work: &mut Work, from: Point) {
    let mut wiring = Wiring::on(work);
    let mut holds = BTreeSet::new();
    for wire in wiring.through(from).into_iter().map(|n| wiring.wire(n)) {
        let is_held = |at: Point| {
            let mut here = wiring.contacts.at(at).iter();
            is_inside(wire, at) && here.any(|c| !matches!(c.kind, Kind::Label { .. } | Kind::Cross))
        };
        let along = wiring.contacts.along(wire.start, wire.end).into_iter();
        holds.extend(along.filter(|&at| is_held(at)));
    }
    holds.remove(&from);
    holds.into_iter().for_each(|at| wiring.break_at(at));
    wiring.finish();
}
