//! Which nets came, went, or join other pins. A net is known by its name, as KiCad knows it, and by the pins it
//! joins, written `R1.2`.

use std::collections::{BTreeMap, BTreeSet};

use ecad_check::parity::Part;
use ecad_model::Board;

use crate::difference::{Difference, How, Kind, Place};

/// The pins each net joins.
pub(crate) type Joins = BTreeMap<String, BTreeSet<String>>;

/// The nets of two boards, by the pads of their parts.
pub(crate) fn of_boards(before: &Board, now: &Board) -> Vec<Difference> {
    changes(&board_joins(before), &board_joins(now))
}

/// The nets of two netlists.
pub(crate) fn of_parts(before: &[Part], now: &[Part]) -> Vec<Difference> {
    changes(&part_joins(before), &part_joins(now))
}

fn board_joins(board: &Board) -> Joins {
    let mut joins = Joins::new();
    for net in board.nets.iter().filter(|n| !n.name.is_empty()) {
        joins.entry(net.name.to_string()).or_default();
    }
    for part in board.footprints.iter() {
        for pad in &part.pads {
            if let Some(net) = board.nets.get(pad.net.0 as usize).filter(|n| !n.name.is_empty()) {
                let pin = format!("{}.{}", part.reference(), pad.number);
                joins.entry(net.name.to_string()).or_default().insert(pin);
            }
        }
    }
    joins
}

fn part_joins(parts: &[Part]) -> Joins {
    let mut joins = Joins::new();
    for part in parts {
        for pin in part.pins.iter().filter(|p| !p.net.is_empty()) {
            let name = format!("{}.{}", part.reference, pin.number);
            joins.entry(pin.net.to_string()).or_default().insert(name);
        }
    }
    joins
}

fn changes(before: &Joins, now: &Joins) -> Vec<Difference> {
    let one = |how, name: &str, what: String| Difference {
        kind: Kind::Net,
        how,
        name: ecad_nets::unescape(name),
        what,
        place: Place::Net(name.to_owned()),
    };
    let mut all = Vec::new();
    for (name, pins) in now {
        match before.get(name) {
            None => all.push(one(How::Added, name, String::new())),
            Some(was) if was != pins => all.push(one(How::Changed, name, rejoined(was, pins))),
            Some(_) => {}
        }
    }
    let gone = before.keys().filter(|name| !now.contains_key(*name));
    all.extend(gone.map(|name| one(How::Removed, name, String::new())));
    all
}

/// Such as `Joins R1.2 and U3.4, no longer C5.1`.
fn rejoined(was: &BTreeSet<String>, is: &BTreeSet<String>) -> String {
    let came: Vec<&str> = is.difference(was).map(String::as_str).collect();
    let went: Vec<&str> = was.difference(is).map(String::as_str).collect();
    let mut said = Vec::new();
    if !came.is_empty() {
        said.push(format!("joins {}", few(&came)));
    }
    if !went.is_empty() {
        said.push(format!("no longer {}", few(&went)));
    }
    let sentence = said.join(", ");
    match sentence.get(..1) {
        Some(first) => first.to_uppercase() + &sentence[1..],
        None => sentence,
    }
}

/// Up to three names, and how many more.
fn few(names: &[&str]) -> String {
    match names {
        [one] => (*one).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, c, rest @ ..] => format!("{a}, {b}, {c} and {} more", rest.len()),
        [] => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nets_that_came_went_or_join_other_pins() {
        let joins = |all: &[(&str, &[&str])]| -> Joins {
            let pins = |p: &[&str]| p.iter().map(|s| s.to_string()).collect();
            all.iter().map(|(n, p)| (n.to_string(), pins(p))).collect()
        };
        let before = joins(&[("GND", &["R1.1", "C1.2"]), ("OLD", &["R2.1"]), ("VCC", &["U1.8"])]);
        let now = joins(&[("GND", &["R1.1", "C2.2"]), ("NEW", &[]), ("VCC", &["U1.8"])]);
        let found: Vec<_> = changes(&before, &now)
            .into_iter()
            .map(|d| (d.how, d.name, d.what))
            .collect();
        assert_eq!(
            found,
            [
                (How::Changed, "GND".into(), "Joins C2.2, no longer C1.2".into()),
                (How::Added, "NEW".into(), String::new()),
                (How::Removed, "OLD".into(), String::new()),
            ]
        );
        assert_eq!(few(&["a", "b", "c", "d", "e"]), "a, b, c and 2 more");
    }
}
