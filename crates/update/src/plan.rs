//! From accepted differences to one step on the board.

use std::collections::{BTreeMap, HashMap};

use ecad_check::parity::{Change, Difference, renamed_nets};
use ecad_edit::Update;
use ecad_model::{Board, LibraryFootprints, NetClass, Point};

use crate::nets::{NetNumbers, is_loose};
use crate::part::{changed_part, new_part};
use crate::{copper, packing};

/// Everything to do so that the accepted differences are gone. `class_of` gives the class of a net by its name, for
/// nets that the board lacks. What has an [`obstacle`](crate::Proposal::obstacle) must not be among them.
pub fn plan(
    board: &Board,
    accepted: &[Difference],
    footprints: &LibraryFootprints,
    class_of: &mut dyn FnMut(&str) -> NetClass,
) -> Update {
    let mut nets = NetNumbers::of(board, class_of);
    let mut update = Update::default();
    let mut by_part: BTreeMap<usize, Vec<&Difference>> = BTreeMap::new();
    let mut new = vec![];
    for difference in accepted {
        match (&difference.change, difference.footprint) {
            (Change::Add, _) => new.push(difference),
            (Change::Remove | Change::RemoveRepeated(_), Some(at)) => update.remove.push(at as u32),
            (_, Some(at)) => by_part.entry(at).or_default().push(difference),
            (_, None) => {}
        }
    }
    let mut moved = HashMap::new();
    for (at, changes) in by_part {
        let Some(old) = board.footprints.get(at) else {
            continue;
        };
        let (change, pads) = changed_part(&changes, old, board, footprints, &mut nets);
        moved.extend(pads.into_iter().map(|(pad, net)| ((at, pad), net)));
        update.parts.push((at as u32, change));
    }
    let renamed = renamed_nets(board, accepted).into_iter();
    // A pad that joins nothing any more takes no settings from the net it was on.
    let renamed = renamed.filter(|name| !is_loose(&name.to));
    update.renamed = renamed.map(|name| (name.from, name.to)).collect();
    update.copper = copper::follow(board, accepted, &moved, &mut nets);
    for part in new.iter().filter_map(|d| d.part.as_deref()) {
        if let Some(new) = new_part(part, board, footprints, &mut nets) {
            update.add.push((Point::ZERO, new));
        }
    }
    packing::place(&mut update.add, board);
    update.nets = nets.new;
    update
}
