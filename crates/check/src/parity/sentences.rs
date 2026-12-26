//! How a change reads.

use ecad_model::{Board, Footprint};
use ecad_nets::unescape;

use super::pads::net_of;
use super::{Change, Mark, Part};

/// What differs, in a sentence. `part` is missing when no part asks for the footprint, and `footprint` when
/// it is still to be placed.
pub(super) fn sentence(change: &Change, part: Option<&Part>, footprint: Option<&Footprint>, board: &Board) -> String {
    let own_reference = footprint.map_or("", |f| f.reference());
    let reference = part.map_or(own_reference, |p| &p.reference);
    let or_none = |text: &str| if text.is_empty() { "none".into() } else { unescape(text) };
    let own = |name: &str| or_none(footprint.and_then(|f| f.property(name)).unwrap_or(""));
    let library = or_none(footprint.map_or("", |f| &f.library));
    match change {
        Change::Add => {
            let value = part.map_or("", |p| &p.value);
            format!("{reference} ({value}) isn't on the board.")
        }
        Change::Remove => format!("{reference} isn't in the schematic."),
        Change::RemoveRepeated(_) => format!("{reference} is on the board more than once."),
        Change::Rename(to) => format!("{} is {to} in the schematic.", own("Reference")),
        Change::Link(_) => format!("{reference} is linked to a different symbol."),
        Change::SetValue(to) => format!("{reference} has value {}, schematic has {to}.", own("Value")),
        Change::Replace(to) if to.is_empty() => {
            format!("{reference} has footprint {library} but none in the schematic.")
        }
        Change::Replace(to) => format!("{reference} has footprint {library}, schematic has {to}."),
        Change::OddFootprint(filters) => format!(
            "Footprint {library} of {reference} doesn't match the symbol's filters: {}.",
            filters.join(" ")
        ),
        Change::SetField { name, value } => {
            format!(
                "{reference} has {name} {}, schematic has {}.",
                own(name),
                or_none(value)
            )
        }
        Change::SetMark(mark, on) => {
            let mark = match mark {
                Mark::DoNotFit => "do not place",
                Mark::NotInBom => "excluded from BOM",
                Mark::NotInPositions => "excluded from position files",
            };
            let (has, other) = if *on { ("lacks", "has") } else { ("has", "lacks") };
            format!("{reference} {has} \"{mark}\", its symbol {other}.")
        }
        Change::MoveToNet { pad, net } => {
            let pad = footprint.and_then(|f| f.pads.get(*pad));
            let number = pad.map_or("", |p| &p.number);
            let own = or_none(pad.map_or("", |p| net_of(p, board)));
            match net {
                Some(net) => format!(
                    "{reference} pad {number} is on net {own}, schematic has {}.",
                    unescape(net)
                ),
                None => format!("{reference} pad {number} is on net {own}, but the symbol has no pin {number}."),
            }
        }
        Change::MissingPad { number, .. } => {
            format!("{reference} pin {number} has no pad on the footprint.")
        }
    }
}
