//! Pads whose net only has another name that KiCad made up, which is nothing to carry back. Such names, like
//! `Net-(U1A-K)`, change when units are swapped, while what is joined stays the same. A name that a label gives is
//! the designer's, so another one on the board is listed.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_check::parity::{Change, Difference, renamed_nets};
use ecad_model::Board;

/// The pads, as footprint and pad, whose differences are only of a name. A net that two nets of the board would
/// both become, or that the board already has, is a change of wiring and not of a name.
pub(super) fn only_renamed(board: &Board, differences: &[Difference]) -> HashSet<(usize, usize)> {
    let renames = renamed_nets(board, differences);
    let froms: HashSet<&str> = renames.iter().map(|r| &*r.from).collect();
    let mut targets: HashMap<&str, usize> = HashMap::new();
    for rename in &renames {
        *targets.entry(&rename.to).or_default() += 1;
    }
    // A board may list nets that no pad is on, so only pads say whether it has one.
    let used: HashSet<&str> = board
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter_map(|p| board.nets.get(p.net.0 as usize))
        .map(|n| &*n.name)
        .collect();
    let on_board = |name: &str| used.contains(name) && !froms.contains(name);
    let names: HashMap<Arc<str>, Arc<str>> = renames
        .iter()
        .filter(|r| is_made_up(&r.from) && is_made_up(&r.to))
        .filter(|r| targets[&*r.to] == 1 && !on_board(&r.to))
        .map(|r| (r.from.clone(), r.to.clone()))
        .collect();
    let mut pads = HashSet::new();
    for difference in differences {
        let (Change::MoveToNet { pad, net: Some(to) }, Some(at)) = (&difference.change, difference.footprint) else {
            continue;
        };
        let own = board.footprints.get(at).and_then(|f| f.pads.get(*pad));
        let from = own
            .and_then(|p| board.nets.get(p.net.0 as usize))
            .map(|n| n.name.clone());
        if from.and_then(|from| names.get(&from)) == Some(to) {
            pads.insert((at, *pad));
        }
    }
    pads
}

/// Whether KiCad made the name up from a pin, as it does for nets that no label names.
fn is_made_up(net: &str) -> bool {
    net.rsplit('/').next().is_some_and(|last| last.starts_with("Net-("))
}
