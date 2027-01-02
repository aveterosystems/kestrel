//! Capacitors that are joined in parallel and are there for one thing, such as those at the output of a converter. They
//! stand in a row, so that one piece of copper on each side joins all of them.

use std::collections::BTreeMap;

use ecad_model::{Board, NetId};
use ecad_needs::is_connector;
use ecad_place::{Need, Thing, Wish};

/// In millimetres of wire for each that one is out of the row.
const IN_ROW: f64 = 2.0;

/// A wish for each bank. `wishes` say which circuit a part is in, and which pin it serves: those of a chip's many pins
/// each stand at their own.
pub(super) fn banks(board: &Board, wishes: &[Wish]) -> Vec<Wish> {
    let circuit = |part: u32| {
        wishes.iter().position(|wish| match &wish.need {
            Need::Module(parts) | Need::Block(parts) => parts.contains(&part),
            _ => false,
        })
    };
    let serves = |part: u32| {
        wishes.iter().find_map(|wish| match &wish.need {
            Need::Near {
                thing: Thing::Pad(own),
                to,
                ..
            } if own.part == part => Some((to.part, to.pad)),
            _ => None,
        })
    };
    let mut banks: BTreeMap<_, Vec<u32>> = BTreeMap::new();
    for (n, part) in (0..).zip(board.footprints.iter()) {
        let [one, other] = &part.pads[..] else { continue };
        if one.net == other.net
            || [one, other].iter().any(|pad| pad.net == NetId::NONE)
            || is_connector(part.reference())
        {
            continue;
        }
        let nets = (one.net.0.min(other.net.0), one.net.0.max(other.net.0));
        let key = (&part.library, nets, circuit(n), serves(n));
        banks.entry(key).or_default().push(n);
    }
    let several = banks.into_values().filter(|parts| parts.len() > 1);
    let wish = |parts| Wish {
        need: Need::Ranks(parts),
        weight: IN_ROW,
    };
    several.map(wish).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Footprint, Pad};
    use ecad_place::PadRef;

    use super::*;

    #[test]
    fn capacitors_in_parallel_are_a_bank_but_not_those_at_pins_of_their_own_or_of_another_circuit() {
        let part = |library: &str, nets: [u32; 2]| {
            let pad = |net| Pad {
                net: NetId(net),
                ..Pad::default()
            };
            Arc::new(Footprint {
                library: library.into(),
                pads: nets.map(pad).to_vec(),
                ..Footprint::default()
            })
        };
        let large = part("C:1210", [2, 1]);
        let small = part("C:0402", [2, 1]);
        let parts = vec![
            large.clone(),
            part("C:1210", [1, 2]),
            large.clone(),
            large,
            small.clone(),
            small,
            part("C:1210", [3, 1]),
        ];
        let board = Board {
            footprints: Arc::new(parts),
            ..Board::default()
        };
        let near = |part, pad| Need::Near {
            thing: Thing::Pad(PadRef { part, pad: 0 }),
            to: PadRef { part: 9, pad },
            distance: 0,
        };
        let needs = [
            near(4, 0),
            near(5, 1),
            Need::Module(vec![0, 1]),
            Need::Module(vec![2, 3, 4, 5, 6]),
        ];
        let found = banks(&board, &needs.map(|need| Wish { need, weight: 1.0 }));
        let found: Vec<Need> = found.into_iter().map(|wish| wish.need).collect();
        assert_eq!(found, [Need::Ranks(vec![0, 1]), Need::Ranks(vec![2, 3])]);
    }
}
