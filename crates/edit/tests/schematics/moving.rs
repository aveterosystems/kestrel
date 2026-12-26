//! Moving and turning things, with their wires and without.

use ecad_edit::schematic::{Corners, *};
use ecad_edit::{Axis, Edge};
use ecad_model::*;
use ecad_nets::Item;

use super::small::*;

pub fn two_parts() -> Small {
    Small::default()
        .part(resistor(), "R1", 0, 0)
        .part(resistor(), "R2", 14, 0)
}

#[test]
fn a_straight_wire_bends_near_the_pin_that_stays() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0]]).open();
    let before = joined(h.schematic());
    h.apply(&drag(&[Item::Symbol(0)], 0, 4)).unwrap();
    assert_eq!(wires(&h), [[2, 4, 11, 4], [11, 0, 11, 4], [11, 0, 12, 0]]);
    assert_eq!(joined(h.schematic()), before);
    // Back again, and it is straight.
    h.apply(&drag(&[Item::Symbol(0)], 0, -4)).unwrap();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
    h.undo();
    h.undo();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
}

#[test]
fn a_corner_goes_along() {
    let mut h = two_parts().wires(&[[2, 0, 6, 0], [6, 0, 6, 8]]).open();
    h.apply(&drag(&[Item::Symbol(0)], 1, 3)).unwrap();
    assert_eq!(wires(&h), [[3, 3, 6, 3], [6, 3, 6, 8]]);
}

#[test]
fn a_corner_between_two_parts_that_move_goes_along() {
    let upright = def("Device:U", &[("1", 0, 0)]);
    let small = Small::default().part(resistor(), "R1", 0, 0).part(upright, "U1", 6, 8);
    let mut h = small.wires(&[[2, 0, 6, 0], [6, 0, 6, 8]]).open();
    h.apply(&drag(&[Item::Symbol(0), Item::Symbol(1)], 5, 5)).unwrap();
    assert_eq!(wires(&h), [[7, 5, 11, 5], [11, 5, 11, 13]]);
}

#[test]
fn a_loose_end_goes_along_with_its_label() {
    let mut h = two_parts().wires(&[[2, 0, 6, 0]]).label("A", 6, 0).open();
    h.apply(&drag(&[Item::Symbol(0)], 1, 3)).unwrap();
    assert_eq!(wires(&h), [[3, 3, 6, 3]]);
    assert_eq!(h.schematic().sheets[0].labels[0].at, at(6, 3));
    // Past its end it does not turn round, which would run it through the part.
    h.apply(&drag(&[Item::Symbol(0)], 10, 0)).unwrap();
    assert_eq!(wires(&h), [[13, 3, 16, 3]]);
    assert_eq!(h.schematic().sheets[0].labels[0].at, at(16, 3));
}

#[test]
fn pins_that_touch_get_a_wire_between_them() {
    let small = Small::default()
        .part(resistor(), "R1", 0, 0)
        .part(resistor(), "R2", 4, 0);
    let mut h = small.open();
    let before = joined(h.schematic());
    assert_eq!(before, [["R1.2", "R2.1"]]);
    h.apply(&drag(&[Item::Symbol(1)], 3, 0)).unwrap();
    assert_eq!(wires(&h), [[2, 0, 5, 0]]);
    assert_eq!(joined(h.schematic()), before);
}

#[test]
fn a_dot_slides_along_the_wire_it_is_on() {
    let small = Small::default()
        .wires(&[[0, 0, 5, 0], [5, 0, 10, 0], [5, 0, 5, 6]])
        .dots(&[(5, 0)]);
    let mut h = small.open();
    h.apply(&drag(&[Item::Wire(2)], 2, 0)).unwrap();
    assert_eq!(wires(&h), [[0, 0, 7, 0], [7, 0, 7, 6], [7, 0, 10, 0]]);
    assert_eq!(dots(&h), [(7, 0)]);
}

#[test]
fn wires_side_by_side_bend_without_touching() {
    let many = |x: Nm| {
        (0..6)
            .map(|n| (["1", "2", "3", "4", "5", "6"][n as usize], x, n * 2))
            .collect::<Vec<_>>()
    };
    let left = def("Device:U", &many(0));
    let right = def("Device:X", &many(0));
    let small = Small::default().part(left, "U1", 0, 0).part(right, "X1", 30, 0);
    let ends: Vec<[Nm; 4]> = (0..6).map(|n| [0, n * 2, 30, n * 2]).collect();
    let small = small.wires(&ends);
    let mut h = small.open();
    let before = joined(h.schematic());
    assert_eq!(before.len(), 6);
    for (x, y) in [(0, 7), (3, -20), (-5, 1), (0, 12)] {
        h.apply(&drag(&[Item::Symbol(0)], x, y)).unwrap();
        assert_eq!(joined(h.schematic()), before, "after {x} {y}");
        assert_eq!(dots(&h), []);
    }
}

#[test]
fn a_bus_takes_its_entries_along() {
    let small = Small::default()
        .buses(&[[0, 0, 0, 20]])
        .entry((0, 5), (1, 6))
        .wires(&[[1, 6, 9, 6]]);
    let mut h = small.open();
    h.apply(&drag(&[Item::Wire(0)], -3, 0)).unwrap();
    let sheet = &h.schematic().sheets[0];
    assert_eq!(sheet.bus_entries[0], (at(-3, 5), at(-2, 6)));
    assert_eq!(wires(&h), [[-3, 0, -3, 20], [-2, 6, 9, 6]]);
}

#[test]
fn moving_without_wires_leaves_them() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0]]).open();
    let items = vec![on(Item::Symbol(0))];
    h.apply(&Command::Move {
        items,
        by: at(0, 4),
        wires: Wires::Leave,
    })
    .unwrap();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
    assert_eq!(joined(h.schematic()).len(), 0);
}

#[test]
fn four_quarter_turns_and_two_flips_change_nothing() {
    let mut h = two_parts().wires(&[[2, 0, 6, 0]]).label("A", 6, 0).open();
    let all = |h: &History| {
        let s = &h.schematic().sheets[0];
        format!("{:?} {:?} {:?}", s.symbols, s.wires, s.labels)
    };
    let before = all(&h);
    let items: Vec<SheetItem> = [Item::Symbol(0), Item::Symbol(1), Item::Wire(0), Item::Label(0)]
        .map(on)
        .into();
    let about = Pivot::Point(at(3, 3));
    for _ in 0..2 {
        for clockwise in [true, true, false, true, true, true] {
            h.apply(&Command::Turn {
                items: items.clone(),
                clockwise,
                about,
                wires: Wires::Leave,
            })
            .unwrap();
        }
        for along in [Axis::X, Axis::Y] {
            h.apply(&Command::Mirror {
                items: items.clone(),
                along,
                about,
                wires: Wires::Leave,
            })
            .unwrap();
        }
    }
    assert_eq!(all(&h).replace("-0.0", "0.0"), before);
}

#[test]
fn turned_parts_keep_what_they_are_joined_to() {
    let small = two_parts().wires(&[[2, 0, 12, 0], [-2, 0, -2, 6], [-2, 6, 16, 6], [16, 0, 16, 6]]);
    let mut h = small.open();
    let before = joined(h.schematic());
    assert_eq!(before.len(), 2);
    for clockwise in [false, false, false, true] {
        let items = vec![on(Item::Symbol(0))];
        let turn = Command::Turn {
            items,
            clockwise,
            about: Pivot::Each,
            wires: Wires::Follow(Corners::Right),
        };
        h.apply(&turn).unwrap();
        assert_eq!(joined(h.schematic()), before, "{:?}", wires(&h));
    }
}

#[test]
fn locked_things_stay() {
    let mut h = two_parts().open();
    let both: Vec<SheetItem> = [Item::Symbol(0), Item::Symbol(1)].map(on).into();
    h.apply(&Command::Lock {
        items: both[..1].to_vec(),
        locked: true,
    })
    .unwrap();
    let outcome = h
        .apply(&Command::Move {
            items: both.clone(),
            by: at(1, 1),
            wires: Wires::Leave,
        })
        .unwrap();
    assert_eq!(
        (outcome.locked, outcome.change.changed),
        (both[..1].to_vec(), both[1..].to_vec())
    );
    // The others go by what is locked.
    h.apply(&Command::Align {
        items: both,
        to: Edge::Top,
        wires: Wires::Leave,
    })
    .unwrap();
    assert_eq!(h.schematic().sheets[0].symbols[1].place.at, at(15, 0));
}

#[test]
fn a_selection_follows_a_step_and_its_undo() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0], [0, 9, 9, 9]]).open();
    let change = h
        .apply(&Command::Delete {
            items: vec![on(Item::Symbol(0)), on(Item::Wire(0))],
        })
        .unwrap()
        .change;
    assert_eq!(change.follow(on(Item::Symbol(0))), None);
    assert_eq!(change.follow(on(Item::Field(1, 1))), Some(on(Item::Field(0, 1))));
    assert_eq!(change.follow(on(Item::Wire(1))), Some(on(Item::Wire(0))));
    let back = h.undo().unwrap();
    assert_eq!(back.added, [on(Item::Symbol(0)), on(Item::Wire(0))]);
    assert_eq!(back.follow(on(Item::Pin(0, 1))), Some(on(Item::Pin(1, 1))));
}

#[test]
fn a_wire_finds_its_way_through_a_crowd() {
    // Two rows of pins, each with one gap, and no way with two corners goes through both.
    let row = |x: Nm, gap: Nm| {
        let pins = (-50..=50).filter(|y| *y != gap).map(|y| ("1", x, y));
        def("Device:X", &pins.collect::<Vec<_>>())
    };
    let small = Small::default()
        .part(def("Device:R", &[("2", 0, 0)]), "R1", 12, 0)
        .part(resistor(), "R2", 14, 0)
        .part(row(5, 4), "X1", 0, 0)
        .part(row(8, -4), "X2", 0, 0);
    let mut h = small.open();
    let nets = |h: &History| {
        joined(h.schematic())
            .into_iter()
            .filter(|n| n[0].starts_with('R'))
            .collect::<Vec<_>>()
    };
    h.apply(&drag(&[Item::Symbol(0)], -10, 0)).unwrap();
    assert_eq!(nets(&h), [["R1.2", "R2.1"]]);
    let through = |x: Nm, y: Nm| wires(&h).iter().any(|w| w[1] == y && w[3] == y && w[0] < x && w[2] > x);
    assert!(through(5, 4) && through(8, -4));
}

#[test]
fn several_moves_can_be_one_step() {
    let mut h = two_parts().open();
    let place = |h: &History| h.schematic().sheets[0].symbols[0].place.at;
    h.apply(&drag(&[Item::Symbol(1)], 0, 1)).unwrap();
    h.apply(&drag(&[Item::Symbol(0)], 1, 0)).unwrap();
    let first = h.version();
    h.apply_more(&drag(&[Item::Symbol(0)], 1, 0)).unwrap();
    assert_eq!((h.depth(), place(&h)), (2, at(2, 0)));
    assert_ne!(h.version(), first);
    assert_eq!(h.labels().collect::<Vec<_>>(), ["Move", "Move"]);
    h.undo();
    assert_eq!(place(&h), at(0, 0));
    assert!(!h.go_to(2).is_empty());
    assert_eq!(place(&h), at(2, 0));
    h.go_to(0);
    assert_eq!((h.depth(), h.labels().count()), (0, 2));
}

#[test]
fn a_part_whose_pins_change_places_is_mirrored_where_it_stands() {
    let drawn = [[2, 0, 12, 0], [-2, 0, -2, 6], [-2, 6, 16, 6], [16, 0, 16, 6]];
    let mirror = |along| Command::Mirror {
        items: vec![on(Item::Symbol(0))],
        along,
        about: Pivot::Each,
        wires: Wires::Follow(Corners::Right),
    };
    let mut h = two_parts().wires(&drawn).open();
    let (before, at_first) = (joined(h.schematic()), wires(&h));
    h.apply(&mirror(Axis::X)).unwrap();
    assert_eq!(wires(&h), at_first);
    assert_ne!(joined(h.schematic()), before, "the pins changed places");
    // Top to bottom each pin stays where it is.
    let swapped = joined(h.schematic());
    h.apply(&mirror(Axis::Y)).unwrap();
    assert_eq!((wires(&h), joined(h.schematic())), (at_first, swapped));

    // Pins that go somewhere else keep their wires.
    let aside = def("Device:Q", &[("1", -2, 0), ("2", 2, 2)]);
    let mut h = Small::default()
        .part(aside, "Q1", 0, 0)
        .part(resistor(), "R2", 14, 0)
        .wires(&[[2, 2, 12, 2], [12, 0, 12, 2]])
        .open();
    let before = joined(h.schematic());
    h.apply(&mirror(Axis::X)).unwrap();
    assert_eq!(joined(h.schematic()), before);
}

#[test]
fn a_field_begins_where_it_is_said_to_be_seen() {
    let mut h = two_parts().open();
    let (value, by) = (Item::Field(0, 1), at(3, 1));
    let thing = SheetItem { sheet: 0, item: value };
    let begun = |command: Command| Command::Displaced {
        fields: vec![(thing, by)],
        command: Box::new(command),
    };
    let place = |h: &History| h.schematic().sheets[0].symbols[0].properties[1].text.at;
    // One that does not move stays at its own place, and nothing has changed.
    assert!(h.apply(&begun(drag(&[value], 0, 0))).unwrap().change.is_empty());
    let own = place(&h);
    h.apply(&begun(drag(&[value], 1, 0))).unwrap();
    assert_eq!((place(&h), h.to_undo()), (own + at(4, 1), Some("Move")));
    h.undo();
    // Nor does a locked one, whoever else moves.
    h.apply(&Command::Lock {
        items: vec![SheetItem {
            sheet: 0,
            item: Item::Symbol(0),
        }],
        locked: true,
    })
    .unwrap();
    h.apply(&begun(drag(&[value, Item::Symbol(1)], 1, 0))).unwrap();
    assert_eq!(place(&h), own);
    assert_eq!(h.schematic().sheets[0].symbols[1].place.at, at(15, 0));
}
