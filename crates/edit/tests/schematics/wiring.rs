//! Dots, and pieces of wire that make one.

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::Item;

use super::small::*;

fn draw(kind: WireKind, path: &[(Nm, Nm)]) -> Command {
    let path = path.iter().map(|&(x, y)| at(x, y)).collect();
    Command::Add {
        sheet: 0,
        new: vec![New::Wire { kind, path }],
    }
}

fn delete(items: &[Item]) -> Command {
    Command::Delete {
        items: items.iter().map(|&i| on(i)).collect(),
    }
}

#[test]
fn a_wire_that_ends_on_another_gets_a_dot() {
    let mut h = Small::default().wires(&[[0, 0, 10, 0]]).open();
    h.apply(&draw(WireKind::Wire, &[(5, 5), (5, 0)])).unwrap();
    assert_eq!(dots(&h), [(5, 0)]);
    assert_eq!(wires(&h), [[0, 0, 5, 0], [5, 0, 5, 5], [5, 0, 10, 0]]);
    // Without the third wire the dot goes and the other two are one again.
    let third = h.schematic().sheets[0]
        .wires
        .iter()
        .position(|w| w.start.x == w.end.x)
        .unwrap();
    h.apply(&delete(&[Item::Wire(third as u32)])).unwrap();
    assert_eq!(dots(&h), []);
    assert_eq!(wires(&h), [[0, 0, 10, 0]]);
}

#[test]
fn wires_that_cross_are_joined_only_by_a_dot() {
    let mut h = Small::default().wires(&[[0, 0, 10, 0]]).open();
    h.apply(&draw(WireKind::Wire, &[(5, -5), (5, 5)])).unwrap();
    assert_eq!((dots(&h).len(), wires(&h).len()), (0, 2));
    h.apply(&Command::Add {
        sheet: 0,
        new: vec![New::Junction(at(5, 0))],
    })
    .unwrap();
    assert_eq!((dots(&h).len(), wires(&h).len()), (1, 4));
    h.apply(&delete(&[Item::Junction(0)])).unwrap();
    assert_eq!((dots(&h).len(), wires(&h).len()), (0, 2));
    // A dot in the middle of one wire joins nothing.
    h.apply(&Command::Add {
        sheet: 0,
        new: vec![New::Junction(at(2, 0))],
    })
    .unwrap();
    assert_eq!((dots(&h).len(), wires(&h).len()), (0, 2));
}

#[test]
fn deleting_a_dot_leaves_wires_that_only_cross_or_end_there() {
    let mut h = Small::default()
        .wires(&[[0, 0, 5, 0], [5, 0, 10, 0], [5, 0, 5, 5]])
        .dots(&[(5, 0)])
        .open();
    h.apply(&delete(&[Item::Junction(0)])).unwrap();
    assert_eq!(dots(&h), []);
    assert_eq!(wires(&h), [[0, 0, 10, 0], [5, 0, 5, 5]]);
}

#[test]
fn a_pin_in_the_middle_of_a_wire_gets_a_dot() {
    let mut h = Small::default().part(resistor(), "R1", 7, 0).open();
    h.apply(&draw(WireKind::Wire, &[(5, -5), (5, 5)])).unwrap();
    assert_eq!(dots(&h), [(5, 0)]);
}

#[test]
fn overlapping_pieces_become_one() {
    let mut h = Small::default().wires(&[[0, 0, 6, 0]]).open();
    h.apply(&draw(WireKind::Wire, &[(4, 0), (10, 0)])).unwrap();
    h.apply(&draw(WireKind::Wire, &[(12, 0), (10, 0)])).unwrap();
    h.apply(&draw(WireKind::Wire, &[(3, 0), (5, 0)])).unwrap();
    assert_eq!(wires(&h), [[0, 0, 12, 0]]);
    // The first wire is still the one that was there.
    assert_eq!(h.schematic().sheets[0].wires[0].src, Some(MADE));
    // A bus is no wire.
    h.apply(&draw(WireKind::Bus, &[(12, 0), (15, 0)])).unwrap();
    assert_eq!(wires(&h), [[0, 0, 12, 0], [12, 0, 15, 0]]);
}

#[test]
fn a_wire_through_a_part_does_not_short_it() {
    let mut h = Small::default().part(resistor(), "R1", 5, 0).open();
    h.apply(&draw(WireKind::Wire, &[(0, 0), (10, 0)])).unwrap();
    assert_eq!(wires(&h), [[0, 0, 3, 0], [7, 0, 10, 0]]);
    assert_eq!(dots(&h), []);
}

#[test]
fn tidying_a_sheet_leaves_what_is_joined() {
    let small = Small::default().wires(&[[0, 0, 5, 0], [5, 0, 9, 0], [0, 0, 5, 0], [7, 0, 7, 4], [3, 3, 3, 3]]);
    let mut h = small.dots(&[(5, 0), (5, 0), (7, 0), (20, 20)]).open();
    h.apply(&Command::Tidy { sheet: 0 }).unwrap();
    assert_eq!(dots(&h), [(7, 0)]);
    assert_eq!(wires(&h), [[0, 0, 9, 0], [7, 0, 7, 4]]);
    assert!(h.apply(&Command::Tidy { sheet: 0 }).unwrap().change.is_empty());
}
