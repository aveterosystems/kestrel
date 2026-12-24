//! How a change reads.

use ecad_model::{Board, Footprint};
use ecad_nets::unescape;

use super::pads::net_of;
use super::{Change, Mark, Part};

/// What differs, in a sentence. `part` is missing when no part asks for the footprint, and `footprint` when
/// it is still to be placed.
pub(super) fn sentence(
    change: &Change,
    part: Option<&Part>,
    footprint: Option<&Footprint>,
    board: &Board,
) -> String {
    let own_reference = footprint.map_or("", |f| f.reference());
    let reference = part.map_or(own_reference, |p| &p.reference);
    let or_none = |text: &str| if text.is_empty() { "none".into() } else { unescape(text) };
    let own = |name: &str| or_none(footprint.and_then(|f| f.property(name)).unwrap_or(""));
    let library = or_none(footprint.map_or("", |f| &f.library));
    match change {
        Change::Add => {
            let value = part.map_or("", |p| &p.value);
            format!("{reference} ({value}) is not on the board.")
        }
        Change::Remove => format!("{reference} is not in the schematic."),
        Change::RemoveRepeated(_) => format!("{reference} is on the board more than once."),
        Change::Rename(to) => format!("{} is called {to} in the schematic.", own("Reference")),
        Change::Link(_) => format!("{reference} was made for another symbol than the one it stands for."),
        Change::SetValue(to) => format!("The value of {reference} is {}, not {to}.", own("Value")),
        Change::Replace(to) if to.is_empty() => {
            format!("The schematic has no footprint for {reference}, which has {library}.")
        }
        Change::Replace(to) => format!("The footprint of {reference} is {library}, not {to}."),
        Change::OddFootprint(filters) => format!(
            "Footprint {library} of {reference} does not fit the filters of its symbol: {}.",
            filters.join(" ")
        ),
        Change::SetField { name, value } => {
            format!(
                "The field {name} of {reference} is {}, not {}.",
                own(name),
                or_none(value)
            )
        }
        Change::SetMark(mark, on) => {
            let mark = match mark {
                Mark::DoNotFit => "do not fit",
                Mark::NotInBom => "not in the parts list",
                Mark::NotInPositions => "not in the position files",
            };
            let (has, other) = if *on { ("lacks", "has") } else { ("has", "lacks") };
            format!("{reference} {has} the mark \"{mark}\" that its symbol {other}.")
        }
        Change::MoveToNet { pad, net } => {
            let pad = footprint.and_then(|f| f.pads.get(*pad));
            let number = pad.map_or("", |p| &p.number);
            let own = or_none(pad.map_or("", |p| net_of(p, board)));
            match net {
                Some(net) => format!("Pad {number} of {reference} is on net {own}, not {}.", unescape(net)),
                None => format!("Pad {number} of {reference} is on net {own}, but no pin has that number."),
            }
        }
        Change::MissingPad { number, .. } => {
            format!("{reference} has a pin {number}, but its footprint has no such pad.")
        }
    }
}
