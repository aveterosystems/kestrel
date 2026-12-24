//! How a change reads in a list.

use std::borrow::Cow;

use ecad_check::parity::{Change, Difference, Mark};
use ecad_model::Board;

use crate::nets::{is_loose, net_of};

pub(crate) fn subject(difference: &Difference, board: &Board) -> String {
    let reference = &difference.reference;
    let footprint = difference.footprint.and_then(|f| board.footprints.get(f));
    match &difference.change {
        Change::MoveToNet { pad, .. } => {
            let number = footprint.and_then(|f| f.pads.get(*pad)).map_or("", |p| &p.number);
            format!("{reference} pin {number}")
        }
        Change::MissingPad { number, .. } => format!("{reference} pin {number}"),
        Change::Rename(_) => footprint.map_or("", |f| f.reference()).to_owned(),
        _ => reference.clone(),
    }
}

pub(crate) fn note(difference: &Difference, board: &Board) -> String {
    let footprint = difference.footprint.and_then(|f| board.footprints.get(f));
    let part = difference.part.as_deref();
    match &difference.change {
        Change::Add => part.map_or(String::new(), |p| p.value.clone()),
        Change::Remove => footprint.map_or("", |f| f.value()).to_owned(),
        Change::RemoveRepeated(_) => "On the board more than once".to_owned(),
        Change::Rename(to) => format!("to {to}"),
        Change::Link(_) => "Another symbol".to_owned(),
        Change::SetValue(to) => from_to(footprint.map_or("", |f| f.value()), to),
        // Two of these names never fit beside each other, and the sentence has both.
        Change::Replace(to) => format!("to {}", short_name(to)),
        Change::SetField { name, value } => format!("{name}: {}", or_nothing(value)),
        Change::SetMark(mark, on) => {
            let mark = match mark {
                Mark::DoNotFit => "Do not place",
                Mark::NotInBom => "Not in the parts list",
                Mark::NotInPositions => "Not in the position files",
            };
            format!("{mark}: {}", if *on { "on" } else { "off" })
        }
        Change::MoveToNet { pad, net } => {
            let (own, net) = (net_of(difference, *pad, board), net.as_deref().unwrap_or(""));
            match (is_loose(own), is_loose(net)) {
                (true, true) => "Another name for its loose end".to_owned(),
                (true, false) => short_net(net).into_owned(),
                (false, true) => short_net(own).into_owned(),
                (false, false) => from_to(&short_net(own), &short_net(net)),
            }
        }
        Change::MissingPad { .. } => "No such pad".to_owned(),
        Change::OddFootprint(_) => "Footprint does not fit the symbol".to_owned(),
    }
}

/// What the change means for the board.
pub(crate) fn meaning(difference: &Difference) -> String {
    let more = match &difference.change {
        Change::Add => "It is put beside the board, to be placed.",
        Change::Remove | Change::RemoveRepeated(_) => "It is taken off the board. Its tracks stay.",
        Change::Replace(_) => "The new one takes its place, and keeps its side, angle and texts.",
        Change::Rename(_) => "It keeps its place.",
        Change::Link(_) => "Only the link changes.",
        Change::MoveToNet { net: Some(_), .. } => "Tracks that only lead to pads with the same change go with it.",
        Change::MoveToNet { net: None, .. } => "The pad is on no net then. Its tracks stay.",
        _ => "",
    };
    [&*difference.text, more].join(" ").trim_end().to_owned()
}

fn from_to(from: &str, to: &str) -> String {
    format!("{} to {}", or_nothing(from), or_nothing(to))
}

fn or_nothing(words: &str) -> &str {
    if words.is_empty() { "nothing" } else { words }
}

/// The name without its library.
fn short_name(footprint: &str) -> &str {
    footprint.split_once(':').map_or(footprint, |(_, name)| name)
}

/// A net's name without its sheets.
fn short_net(net: &str) -> Cow<'_, str> {
    let last = net.rsplit('/').next().filter(|last| !last.is_empty());
    last.unwrap_or(net).replace("{slash}", "/").into()
}
