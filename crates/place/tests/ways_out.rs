//! The pins of chips and connectors keep a way out, on their own side and where they lead to the other.

mod made;

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_place::*;
use made::*;

#[test]
fn what_hangs_on_a_pin_of_a_chip_in_a_circuit_leaves_its_other_pins_a_way_out() {
    let pins: Vec<_> = (0..19).map(|n| (0.5 * f64::from(n) - 4.5, -5.0, n + 1)).collect();
    let mut parts = vec![part("U1", (10.0, 11.0), &pins), small("C1", 1, 40)];
    // The signals go to a connector, and a resistor wants to be at the pin in their middle.
    let row: Vec<_> = (1..19).map(|n| (2.0 * f64::from(n) - 19.0, 0.0, n + 1)).collect();
    parts.extend([part("J1", (40.0, 3.0), &row), small("R1", 10, 41)]);
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 2, 30.0, 3.0);
    let at_pin = Need::Near {
        thing: Thing::Pad(PadRef { part: 3, pad: 0 }),
        to: PadRef { part: 0, pad: 9 },
        distance: 0,
    };
    let after = placed(&board, vec![wish(Need::Module(vec![0, 1])), wish(at_pin)]).1;
    let away = pad(&after, 3, 0).distance(pad(&after, 0, 9));
    assert!(away > 2.0e6, "{away}");
}

#[test]
fn parts_leave_room_for_the_vias_of_a_connector_on_the_other_side() {
    let pins = |by: f64| -> Vec<_> { (0..18).map(|n| (by * f64::from(n) - by * 8.5, 0.0, n + 1)).collect() };
    let parts = vec![
        part("J1", (12.0, 3.0), &pins(0.5)),
        part("U1", (40.0, 3.0), &pins(2.0)),
        small("R1", 10, 41),
    ];
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 0, 30.0, 30.0);
    made::put(&mut board, 1, 30.0, 5.0);
    let away = |side: Side| {
        let turned = Command::Place(vec![PartPlace {
            part: 0,
            place: board.footprints[0].place,
            side,
        }]);
        let board = turned.on(&board).unwrap().board;
        let at_pin = Need::Near {
            thing: Thing::Pad(PadRef { part: 2, pad: 0 }),
            to: PadRef { part: 0, pad: 8 },
            distance: 0,
        };
        let after = placed(&board, vec![wish(at_pin)]).1;
        assert_eq!(after.footprints[0].side, side);
        pad(&after, 2, 0).distance(pad(&after, 0, 8))
    };
    assert!(
        away(Side::Top) > 1.5e6 && away(Side::Bottom) > 1.5e6,
        "{:?}",
        away(Side::Bottom)
    );
}
