//! Teardrops kept up with the copper they are on: those of pads, vias and tracks that a step has changed are made
//! anew, as KiCad does with every step.

use std::collections::BTreeSet;

use ecad_edit::{Anchor, Change, Command, Item, Outcome};
use ecad_model::{Board, Point, Zone};

use super::anchors::Spot;
use super::{in_scope, new_teardrops, old_teardrops};

/// The teardrops that a step leaves behind go, and pads and vias that ask for them get new ones. `None` when all are
/// as they should be. `before` is the board that the step began with.
pub fn renew_teardrops(before: &Board, step: &Outcome) -> Option<Command> {
    let (after, change) = (&step.board, &step.change);
    if change.relayered || !(has_teardrops(before) || asks_for_teardrops(after)) {
        return None;
    }
    let is_other = |item: &&Item| !is_same_copper(before, after, change, **item);
    let old: Vec<Item> = change
        .changed
        .iter()
        .filter(is_other)
        .chain(&change.removed)
        .copied()
        .collect();
    let mut new: Vec<Item> = old.iter().filter_map(|&item| change.follow(item)).collect();
    new.extend(&change.added);
    let old = in_scope(before, Some(&copper_of(&old)));
    let mut anchors: BTreeSet<Anchor> = old.iter().filter_map(|spot| follow(spot.anchor, change)).collect();
    anchors.extend(in_scope(after, Some(&copper_of(&new))).iter().map(|spot| spot.anchor));
    let spots: Vec<Spot> = super::spots(after)
        .into_iter()
        .filter(|s| anchors.contains(&s.anchor))
        .collect();

    let left = old_teardrops(before, &old, false)
        .into_iter()
        .filter_map(|zone| change.follow(zone));
    let mut remove: Vec<Item> = left.chain(old_teardrops(after, &spots, false)).collect();
    remove.sort_unstable();
    remove.dedup();
    let wanted: Vec<Spot> = spots.into_iter().filter(|spot| spot.teardrop.enabled).collect();
    let add = new_teardrops(after, &wanted, &remove);
    let there = remove.iter().filter_map(|item| match item {
        Item::Zone(n) => after.zones.get(*n as usize).map(|zone| &**zone),
        _ => None,
    });
    let made = add.iter().filter_map(|new| match new {
        ecad_edit::New::Zone(zone) => Some(&**zone),
        _ => None,
    });
    (outlines(there) != outlines(made)).then_some(Command::Teardrops {
        set: Vec::new(),
        remove,
        add,
        adding: true,
    })
}

/// The teardrops on these parts and vias, and where these tracks run out of any.
pub(crate) fn teardrops_on(board: &Board, items: &[Item]) -> Vec<Item> {
    if !has_teardrops(board) {
        return Vec::new();
    }
    old_teardrops(board, &in_scope(board, Some(&copper_of(items))), false)
}

fn has_teardrops(board: &Board) -> bool {
    board.zones.iter().any(|zone| zone.teardrop)
}

fn asks_for_teardrops(board: &Board) -> bool {
    let mut pads = board.footprints.iter().flat_map(|part| part.pads.iter());
    board.vias.iter().any(|via| via.teardrop.enabled) || pads.any(|pad| pad.teardrop.enabled)
}

/// What teardrops are made for. A teardrop that is moved or deleted by itself stays so.
fn copper_of(items: &[Item]) -> Vec<Item> {
    let is_copper = |item: &&Item| matches!(item, Item::Track(_) | Item::Via(_) | Item::Footprint(_));
    items.iter().filter(is_copper).copied().collect()
}

/// Whether only the texts or fields of a part are others.
fn is_same_copper(before: &Board, after: &Board, change: &Change, item: Item) -> bool {
    let (Item::Footprint(old), Some(Item::Footprint(new))) = (item, change.follow(item)) else {
        return false;
    };
    let parts = before
        .footprints
        .get(old as usize)
        .zip(after.footprints.get(new as usize));
    parts.is_some_and(|(old, new)| (old.place, old.side, &old.pads) == (new.place, new.side, &new.pads))
}

fn follow(anchor: Anchor, change: &Change) -> Option<Anchor> {
    match anchor {
        Anchor::Via(n) => match change.follow(Item::Via(n))? {
            Item::Via(n) => Some(Anchor::Via(n)),
            _ => None,
        },
        Anchor::Pad(part, pad) => match change.follow(Item::Footprint(part))? {
            Item::Footprint(part) => Some(Anchor::Pad(part, pad)),
            _ => None,
        },
    }
}

/// What tells teardrops apart, in one order.
fn outlines<'a>(zones: impl Iterator<Item = &'a Zone>) -> Vec<(u32, u128, Vec<Vec<Point>>)> {
    let mut all: Vec<_> = zones
        .map(|zone| (zone.net.0, zone.layers.0, zone.outline.clone()))
        .collect();
    all.sort_unstable();
    all
}
