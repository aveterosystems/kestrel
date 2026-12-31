//! The main chip in the middle of the board, with room on every side for what leads away from it.

use ecad_model::Board;
use ecad_needs::{Ask, Circuit, Kind, Need, Spot, part_id};
use ecad_place::{Need as Wanted, Wish};

/// How much a millimetre counts that it is from the middle, in millimetres of wire.
const MIDDLE: f64 = 2.5;

/// None for a chip with an antenna, which goes to where that is.
pub(super) fn middle(board: &Board, circuit: &Circuit, needs: &[Need]) -> Option<Wish> {
    let main = circuit.main_part()?;
    let own = Spot::Part(part_id(&board.footprints[main]));
    let leads_to_antenna = |need: &Need| {
        let is_near = matches!(&need.ask, Ask::Near { what, .. } if *what == own);
        need.kind == Kind::Matching && is_near
    };
    (!needs.iter().any(leads_to_antenna)).then_some(Wish {
        need: Wanted::Middle { part: main as u32 },
        weight: MIDDLE,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::*;
    use ecad_needs::{Origin, PinName, Sure};

    use super::*;

    fn part(reference: &str, pins: u32) -> Arc<Footprint> {
        let pad = |n: u32| Pad {
            number: n.to_string().into(),
            net: NetId(n),
            ..Pad::default()
        };
        Arc::new(Footprint {
            properties: vec![Property {
                name: "Reference".into(),
                value: reference.into(),
                text: None,
            }],
            pads: (1..=pins).map(pad).collect(),
            ..Footprint::default()
        })
    }

    #[test]
    fn a_chip_with_an_antenna_does_not_go_to_the_middle() {
        let net = |n: u32| Net {
            name: format!("N{n}").into(),
            class: 0,
        };
        let board = Board {
            nets: Arc::new((0..=32).map(net).collect()),
            footprints: Arc::new(vec![part("U1", 32), part("J1", 2)]),
            ..Board::default()
        };
        let circuit = Circuit::read(&board, &Schematic::default());
        let need = |kind: Kind| Need {
            kind,
            ask: Ask::Near {
                what: Spot::Part(part_id(&board.footprints[0])),
                to: PinName {
                    part: part_id(&board.footprints[1]),
                    number: "1".into(),
                },
                limit: None,
                weight: 1.0,
            },
            reason: String::new(),
            sure: Sure::Likely,
            origin: Origin::Found(None),
        };
        assert!(middle(&board, &circuit, &[need(Kind::Protection)]).is_some());
        assert!(middle(&board, &circuit, &[need(Kind::Matching)]).is_none());
    }
}
