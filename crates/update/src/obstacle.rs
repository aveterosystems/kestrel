//! What stands in the way of a change.

use ecad_check::parity::{Change, Difference, Part};
use ecad_model::{Board, LibraryFootprints};

/// Why the change cannot be carried out, in a sentence. `None` when it can.
pub(crate) fn obstacle(difference: &Difference, board: &Board, footprints: &LibraryFootprints) -> Option<String> {
    let reference = &difference.reference;
    let footprint = difference.footprint.and_then(|f| board.footprints.get(f));
    let is_locked = footprint.is_some_and(|f| f.locked);
    let part = difference.part.as_deref();
    match &difference.change {
        Change::Remove | Change::RemoveRepeated(_) if is_locked => {
            Some(format!("{reference} is locked. Unlock it to take it away."))
        }
        Change::Replace(_) if is_locked => Some(format!("{reference} is locked. Unlock it to change its footprint.")),
        Change::Add => not_found(&part?.footprint, footprints).or_else(|| part.and_then(sums)),
        Change::Replace(name) => not_found(name, footprints).or_else(|| part.and_then(sums)),
        Change::MoveToNet { net, .. } => net.as_ref().filter(|net| has_sum(net)).map(|_| SUMS.to_owned()),
        Change::MissingPad { number, .. } => Some(format!(
            "The footprint has no pad {number}. Choose another footprint or correct the symbol."
        )),
        Change::OddFootprint(_) => Some("Choose a footprint that fits the symbol in the schematic.".to_owned()),
        _ => None,
    }
}

const SUMS: &str = "The name of its net has a sum in it, such as @{1+1}, which cannot be worked out yet.";

fn sums(part: &Part) -> Option<String> {
    part.pins.iter().any(|pin| has_sum(&pin.net)).then(|| SUMS.to_owned())
}

fn has_sum(net: &str) -> bool {
    net.contains("@{")
}

fn not_found(name: &str, footprints: &LibraryFootprints) -> Option<String> {
    if name.is_empty() {
        return Some("No footprint is chosen for it in the schematic.".to_owned());
    }
    match footprints.by_name.get(name) {
        Some(Ok(_)) => None,
        Some(Err(why)) => Some(format!("Its footprint was not found: {why}.")),
        None if !name.contains(':') => Some(format!("Its footprint {name} does not say which library it is from.")),
        None => Some(format!("The library of its footprint {name} cannot be read.")),
    }
}
