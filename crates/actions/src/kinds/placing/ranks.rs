//! Chips and coils of one kind that a board has several of, such as logic gates, or the coils at the outputs of an
//! amplifier. They stand in lines, all turned the same way.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use ecad_model::{Board, Footprint, Nm, Point, Side};
use ecad_needs::is_connector;
use ecad_place::{Need, Wish};

/// Fewer pads than this are a transistor or a passive, which follows the pin that it serves.
const CHIP: usize = 8;
/// What a millimetre out of line counts, in millimetres of wire. A chip has some ten nets that each get a few millimetres
/// longer where it stands and faces as the others do, and that has to be worth it.
const IN_LINE: f64 = 8.0;

/// The same for a coil, which has two nets.
const COIL_IN_LINE: f64 = 2.0;

/// Drawings of one package differ by less than this in their pitch.
const SAME: Nm = 50_000;

/// A wish for each kind of chip. Those in `wishes` that are laid out alike or have a place of their own are left out.
pub(super) fn ranks(board: &Board, wishes: &[Wish]) -> Vec<Wish> {
    let has_place = |wish: &&Wish| {
        matches!(
            wish.need,
            Need::Edge { .. } | Need::Middle { .. } | Need::InFront { .. } | Need::Alike(_)
        )
    };
    let taken: HashSet<u32> = wishes
        .iter()
        .filter(has_place)
        .flat_map(|wish| wish.need.parts())
        .collect();
    let mut kinds: BTreeMap<(Family, bool), Vec<u32>> = BTreeMap::new();
    for (n, part) in (0..).zip(board.footprints.iter()) {
        if (part.pads.len() >= CHIP || is_coil(part)) && !is_connector(part.reference()) && !taken.contains(&n) {
            kinds
                .entry((family(part), part.side == Side::Bottom))
                .or_default()
                .push(n);
        }
    }
    let several = kinds.into_values().filter(|parts| parts.len() > 1);
    let wish = |parts: Vec<u32>| Wish {
        weight: match is_coil(&board.footprints[parts[0] as usize]) {
            true => COIL_IN_LINE,
            false => IN_LINE,
        },
        need: Need::Ranks(parts),
    };
    several.map(wish).collect()
}

fn is_coil(part: &Footprint) -> bool {
    part.pads.len() == 2 && part.reference().starts_with('L') && !part.reference().starts_with("LED")
}

/// What looks alike on a board.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Family<'a> {
    /// Two rows of pins so far apart along the row, however many there are: SOIC-8 to SOIC-20 are one. Whether the rows
    /// go down the part before it is turned.
    Rows {
        pitch: Nm,
        is_down: bool,
    },
    Footprint(&'a str),
}

fn family(part: &Footprint) -> Family<'_> {
    let rows = |across: fn(Point) -> Nm, along: fn(Point) -> Nm| {
        let sides: BTreeSet<Nm> = part.pads.iter().map(|pad| across(pad.at)).collect();
        // One in the middle carries heat.
        let (first, last) = (*sides.first()?, *sides.last()?);
        let is_rows = part
            .pads
            .iter()
            .filter(|pad| ![first, last].contains(&across(pad.at)))
            .count()
            <= 1;
        let pins: BTreeSet<Nm> = part
            .pads
            .iter()
            .filter(|pad| across(pad.at) == first)
            .map(|pad| along(pad.at))
            .collect();
        let pitch = pins
            .iter()
            .zip(pins.iter().skip(1))
            .map(|(a, b)| (b - a + SAME / 2) / SAME)
            .min()?;
        (is_rows && first < last && pins.len() * 2 >= CHIP).then_some(pitch)
    };
    let down = rows(|at| at.x, |at| at.y).map(|pitch| Family::Rows { pitch, is_down: true });
    let across = || rows(|at| at.y, |at| at.x).map(|pitch| Family::Rows { pitch, is_down: false });
    down.or_else(across).unwrap_or(Family::Footprint(&part.library))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Footprint, Pad, Property};

    use super::*;

    #[test]
    fn chips_of_one_kind_belong_in_line_and_others_do_not() {
        let part = |library: &str, pads: usize| {
            Arc::new(Footprint {
                library: library.into(),
                pads: vec![Pad::default(); pads],
                ..Footprint::default()
            })
        };
        let (gate, small, other) = (part("SO:SO-14", 14), part("R:0402", 2), part("QFP:64", 64));
        let board = Board {
            footprints: Arc::new(vec![gate.clone(), small.clone(), gate.clone(), other, small, gate]),
            ..Board::default()
        };
        let kinds =
            |wishes: &[Wish]| -> Vec<Need> { ranks(&board, wishes).into_iter().map(|wish| wish.need).collect() };
        assert_eq!(kinds(&[]), [Need::Ranks(vec![0, 2, 5])]);
        let middle = Wish {
            need: Need::Middle { part: 0 },
            weight: 1.0,
        };
        assert_eq!(kinds(&[middle]), [Need::Ranks(vec![2, 5])]);
    }

    #[test]
    fn coils_of_one_kind_belong_in_line_but_lights_do_not() {
        let part = |reference: &str| {
            Arc::new(Footprint {
                library: "Any:Two_pads".into(),
                pads: vec![Pad::default(); 2],
                properties: vec![Property {
                    name: "Reference".into(),
                    value: reference.into(),
                    text: None,
                }],
                ..Footprint::default()
            })
        };
        let of = |names: [&str; 3]| Board {
            footprints: Arc::new(names.map(part).to_vec()),
            ..Board::default()
        };
        let found = ranks(&of(["L1", "R1", "L2"]), &[]);
        assert_eq!(found[0].need, Need::Ranks(vec![0, 2]));
        assert_eq!(found[0].weight, COIL_IN_LINE);
        assert!(ranks(&of(["LED1", "R1", "LED2"]), &[]).is_empty());
    }
}
