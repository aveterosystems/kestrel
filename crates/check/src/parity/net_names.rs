//! Nets that only have another name.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::Board;

use super::pads::net_of;
use super::{Change, Difference};

/// A net all of whose pads go to one other net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewName {
    pub from: Arc<str>,
    pub to: Arc<str>,
}

/// The nets whose tracks, vias and zones should follow their pads, once all these differences are
/// accepted: every pad that stays on the board leaves for the same net.
pub fn renamed_nets(board: &Board, differences: &[Difference]) -> Vec<NewName> {
    let mut moved: HashMap<(usize, usize), Option<Arc<str>>> = HashMap::new();
    let mut gone = vec![false; board.footprints.len()];
    for d in differences {
        match (&d.change, d.footprint) {
            (Change::MoveToNet { pad, net }, Some(f)) => drop(moved.insert((f, *pad), net.clone())),
            (Change::Remove | Change::RemoveRepeated(_), Some(f)) => gone[f] = true,
            _ => {}
        }
    }
    // Where the pads of each net go. `None` once they do not all go to one other net.
    let mut names: BTreeMap<&str, Option<Arc<str>>> = BTreeMap::new();
    for (f, footprint) in board.footprints.iter().enumerate().filter(|(f, _)| !gone[*f]) {
        for (p, pad) in footprint.pads.iter().enumerate() {
            let to = moved.get(&(f, p)).cloned().flatten();
            let all = names.entry(net_of(pad, board)).or_insert_with(|| to.clone());
            if *all != to {
                *all = None;
            }
        }
    }
    let renamed = names.into_iter().filter(|(from, _)| !from.is_empty());
    renamed
        .filter_map(|(from, to)| {
            Some(NewName {
                from: from.into(),
                to: to?,
            })
        })
        .collect()
}
