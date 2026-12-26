//! How a change to the schematic reads in a list.

use ecad_check::parity::{Change, Difference};
use ecad_model::Board;

use super::Back;
use crate::nets::net_of;
use crate::{Kind, Proposal};

/// A reference, value or footprint that the schematic takes from the board.
pub(super) fn proposal(difference: Difference, back: Back) -> Proposal {
    let reference = difference.reference.clone();
    let (kind, note, meaning, obstacle) = match &back {
        Back::Reference(to) => (
            Kind::Rename,
            format!("to {to}"),
            format!("{reference} is called {to} on the board. Every unit of it takes that reference."),
            (to.is_empty() || to.ends_with('?')).then(|| "It has no number on the board.".to_owned()),
        ),
        Back::Value(to) => {
            let own = difference.part.as_ref().map_or("", |p| &p.value);
            (
                Kind::Value,
                format!("{} to {}", or_nothing(own), or_nothing(to)),
                format!("The value of {reference} is {} on the board.", or_nothing(to)),
                None,
            )
        }
        Back::Footprint(to) => (
            Kind::Replace,
            format!("to {}", to.split_once(':').map_or(&**to, |(_, name)| name)),
            format!("The footprint of {reference} is {to} on the board. Its symbol takes that footprint."),
            None,
        ),
        // Swaps are worded by `units`, with the units they swap.
        Back::SwapUnits => (Kind::SwapUnits, String::new(), difference.text.clone(), None),
    };
    Proposal {
        kind,
        subject: reference,
        note,
        meaning,
        obstacle,
        difference,
        back: Some(back),
    }
}

/// Two units of a part that change places, with the units they have now.
pub(super) fn units(difference: Difference, (a, b): (u32, u32)) -> Proposal {
    let (a, b) = (letter(a), letter(b));
    let reference = &difference.reference;
    Proposal {
        kind: Kind::SwapUnits,
        subject: reference.clone(),
        note: format!("Units {a} and {b}"),
        meaning: format!(
            "Units {a} and {b} of {reference} were swapped on the board. The two symbols swap units, and their wires stay."
        ),
        obstacle: None,
        difference,
        back: Some(Back::SwapUnits),
    }
}

/// Two pins of a part whose nets the board has the other way round.
// shortcut: pins are not moved in the drawing of a symbol, as KiCad does only when asked to, since the library
// symbols of a sheet are written as they were read; move them once drawings of symbols are written from the model.
pub(super) fn pins(difference: Difference, [a, b]: [&str; 2]) -> Proposal {
    let reference = &difference.reference;
    Proposal {
        kind: Kind::SwapPins,
        subject: format!("{reference} pins {a} and {b}"),
        note: String::new(),
        meaning: format!("Pins {a} and {b} of {reference} were swapped on the board."),
        obstacle: Some(format!("Swap the wires of pins {a} and {b} by hand.")),
        difference,
        back: None,
    }
}

/// A pad on another net than its pin, which only the wiring of the schematic can put right.
pub(super) fn net(difference: Difference, board: &Board) -> Proposal {
    let Change::MoveToNet { pad, .. } = difference.change else {
        return elsewhere(difference, String::new(), String::new());
    };
    let footprint = difference.footprint.and_then(|f| board.footprints.get(f));
    let number = footprint.and_then(|f| f.pads.get(pad)).map_or("", |p| &p.number);
    let net = net_of(&difference, pad, board);
    let subject = format!("{} pin {number}", difference.reference);
    let meaning = format!("{} Nets are not changed from the board.", difference.text);
    let net = net.rsplit('/').next().unwrap_or(net).to_owned();
    let mut proposal = elsewhere(difference, subject, meaning);
    proposal.obstacle = Some(format!("Wire it to {} by hand.", or_nothing(&net)));
    proposal
}

/// A footprint that no part of the schematic asks for.
pub(super) fn not_in_schematic(difference: Difference, board: &Board) -> Proposal {
    let footprint = difference.footprint.and_then(|f| board.footprints.get(f));
    let value = footprint.map_or("", |f| f.value()).to_owned();
    let subject = difference.reference.clone();
    let meaning = difference.text.clone();
    let mut proposal = elsewhere(difference, subject, meaning);
    proposal.note = value;
    proposal.obstacle = Some("Place its symbol in the schematic, or delete it from the board.".to_owned());
    proposal
}

fn elsewhere(difference: Difference, subject: String, meaning: String) -> Proposal {
    Proposal {
        kind: Kind::ElseWhere,
        subject,
        note: String::new(),
        meaning,
        obstacle: None,
        difference,
        back: None,
    }
}

/// What a unit is called after the reference, as KiCad shows it: A for 1, up to Z, and the number beyond.
fn letter(unit: u32) -> String {
    match unit {
        1..=26 => char::from(b'A' + unit as u8 - 1).to_string(),
        _ => unit.to_string(),
    }
}

fn or_nothing(words: &str) -> &str {
    if words.is_empty() { "nothing" } else { words }
}
