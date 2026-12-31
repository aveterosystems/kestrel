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
fn a_part_leaves_room_for_the_vias_of_a_connector_on_the_other_side() {
    let away = |pins: u32| {
        let row: Vec<_> = (0..pins)
            .map(|n| (0.5 * f64::from(n) - 0.25 * f64::from(pins - 1), 0.0, n + 1))
            .collect();
        let parts = vec![
            part("J1", (12.0, 3.0), &row),
            part("U1", (12.0, 3.0), &row),
            small("R1", 30, 31),
        ];
        let mut board = board((30.0, 30.0), parts);
        made::put(&mut board, 0, 15.0, 20.0);
        made::put(&mut board, 1, 15.0, 5.0);
        let below = Command::Place(vec![PartPlace {
            part: 0,
            place: board.footprints[0].place,
            side: Side::Bottom,
        }]);
        let board = below.on(&board).unwrap().board;
        // It would be right over the pins.
        let within = Need::Within {
            parts: vec![2],
            area: Rect::around([Point::mm(13.0, 18.0), Point::mm(17.0, 22.0)]),
            firm: false,
        };
        let after = placed(
            &board,
            vec![Wish {
                need: within,
                weight: 15.0,
            }],
        )
        .1;
        let own = around(&after, 2);
        (own.min.y - mm(20.0)).max(mm(20.0) - own.max.y)
    };
    // A few pins can be led round it.
    assert!(away(4) < mm(0.5) && away(9) >= mm(1.5), "{} and {}", away(4), away(9));
}

#[test]
fn what_serves_a_pin_does_not_shut_it_in_with_its_wrong_end() {
    let side = |x: f64, first: u32| (0..5).map(move |n| (x, 0.5 * f64::from(n) - 1.0, first + n));
    let pins: Vec<_> = side(-1.5, 1).chain(side(1.5, 6)).collect();
    let parts = vec![part("U1", (4.0, 3.0), &pins), small("R1", 3, 4)];
    let mut board = board((20.0, 20.0), parts);
    made::put(&mut board, 0, 10.0, 10.0);
    change(&mut board, 0, |f| f.locked = true);
    // The pad on the fourth pin is wanted at the third, which would be right in front of that.
    let at_pin = Need::Near {
        thing: Thing::Pad(PadRef { part: 1, pad: 1 }),
        to: PadRef { part: 0, pad: 2 },
        distance: 0,
    };
    let after = placed(&board, vec![wish(at_pin)]).1;
    let (pin, wrong) = (pad(&after, 0, 2), pad(&after, 1, 1));
    // The pin and the pad are 0.4 mm wide.
    let (aside, ahead) = ((pin.y - wrong.y).abs(), pin.x - wrong.x);
    assert!(aside >= mm(0.4) || ahead < 0, "{aside} {ahead}");
}

#[test]
fn a_part_in_front_of_the_few_pins_of_a_chip_leaves_room_for_a_track() {
    let side = |x: f64, first: u32| (0..4).map(move |n| (x, 0.5 * f64::from(n) - 0.75, first + n));
    let pins: Vec<_> = side(-1.5, 1).chain(side(1.5, 5)).collect();
    let parts = vec![
        part("U1", (3.4, 3.0), &pins),
        part("U2", (4.0, 3.0), &pins),
        part("R1", (1.4, 0.6), &[(-0.4, 0.0, 30), (0.4, 0.0, 31)]),
    ];
    let mut board = board((30.0, 20.0), parts);
    made::put(&mut board, 0, 8.2, 10.0);
    made::put(&mut board, 1, 24.0, 10.0);
    change(&mut board, 0, |f| f.locked = true);
    change(&mut board, 1, |f| f.locked = true);
    // It would be right at the pins on the right.
    let within = Need::Within {
        parts: vec![2],
        area: Rect::around([Point::mm(9.7, 9.5), Point::mm(10.3, 10.5)]),
        firm: false,
    };
    let within = Wish {
        need: within,
        weight: 5.0,
    };
    let after = placed(&board, vec![within]).1;
    let nearest = (0..2).map(|n| pad(&after, 2, n).x).min().unwrap_or(0);
    // The pads are 0.4 mm wide, and those of the chip end at 9.9 mm.
    let is_in_front = (0..2).any(|n| (pad(&after, 2, n).y - mm(10.0)).abs() < mm(1.15));
    assert!(!is_in_front || nearest - mm(0.2) - mm(9.9) >= mm(0.6), "{nearest}");
}
