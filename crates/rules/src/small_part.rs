//! Which parts stand up in the oven when the solder at one end melts before that at the other.

use std::collections::BTreeSet;

use ecad_model::{Footprint, MM, Pad, PadKind};

/// The largest pads of a 1206 for soldering by hand, in square nanometres. Larger ones belong to parts too heavy to be
/// lifted, whose copper is there for a current.
const LARGEST_PAD: i128 = 5 * (MM as i128) * (MM as i128) / 2;
/// Fuses, beads and coils carry what a supply gives, which spokes would choke.
const IN_THE_SUPPLY: [&str; 3] = ["F", "FB", "L"];

/// How many pads with different numbers a part has.
pub fn count_ends(part: &Footprint) -> usize {
    let numbers = part.pads.iter().map(|pad| pad.number.as_ref());
    numbers
        .filter(|number| !number.is_empty())
        .collect::<BTreeSet<_>>()
        .len()
}

/// Whether a part has two ends, both on the surface, and is no larger than a 1206. Both of its pads need about the same
/// copper, so spokes join them to an area. Fuses, beads and coils don't count.
pub fn is_small_with_two_ends(part: &Footprint) -> bool {
    let is_small =
        |pad: &Pad| pad.kind == PadKind::Smd && i128::from(pad.size.0) * i128::from(pad.size.1) <= LARGEST_PAD;
    let reference = part.reference();
    let letters = reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    let mut ends = part.pads.iter().filter(|pad| !pad.number.is_empty());
    count_ends(part) == 2 && ends.all(is_small) && !IN_THE_SUPPLY.contains(&letters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{Property, mm};

    fn part(reference: &str, numbers: &[&str], kind: PadKind, size: (f64, f64)) -> Footprint {
        let pad = |number: &&str| Pad {
            number: (*number).into(),
            kind,
            size: (mm(size.0), mm(size.1)),
            ..Pad::default()
        };
        Footprint {
            properties: vec![Property {
                name: "Reference".into(),
                value: reference.into(),
                text: None,
            }],
            pads: numbers.iter().map(pad).collect(),
            ..Footprint::default()
        }
    }

    #[test]
    fn chips_fuses_and_large_parts_do_not_count() {
        let is_small =
            |reference, numbers: &[&str], kind, size| is_small_with_two_ends(&part(reference, numbers, kind, size));
        let (smd, two) = (PadKind::Smd, ["1", "2"]);
        // An 0402, and a 1206 for soldering by hand.
        assert!(is_small("C1", &two, smd, (0.56, 0.62)));
        assert!(is_small("R12A", &two, smd, (1.35, 1.8)));
        // A pad in two halves, and one that only holds paste.
        assert!(is_small("D3", &["1", "1", "2", ""], smd, (0.6, 0.6)));
        // A 1210, and an SMA diode.
        assert!(!is_small("C1", &two, smd, (1.15, 2.7)));
        assert!(!is_small("D1", &two, smd, (2.5, 1.8)));
        assert!(!is_small("U1", &["1", "2", "3"], smd, (0.6, 0.6)));
        assert!(!is_small("C1", &two, PadKind::Through, (1.0, 1.0)));
        assert!(!is_small("TP1", &["1"], smd, (1.0, 1.0)));
        for carries_a_supply in ["F1", "FB2", "L3"] {
            assert!(!is_small(carries_a_supply, &two, smd, (0.8, 0.95)));
        }
    }
}
