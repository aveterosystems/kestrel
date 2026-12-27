//! Taking a stretch out of a wire.

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::Item;

use super::moving::two_parts;
use super::small::*;

fn cut(wire: u32, from: (Nm, Nm), to: (Nm, Nm)) -> Command {
    Command::BreakWire {
        wire: on(Item::Wire(wire)),
        from: at(from.0, from.1),
        to: at(to.0, to.1),
    }
}

/// The stretch of two steps around a place that is this many hundredths of a step along.
fn around(ends: [Nm; 4], x: Nm, y: Nm) -> [f64; 4] {
    let [a, b, c, d] = ends;
    let pointer = Point::new(x * STEP / 100, y * STEP / 100);
    let (from, to) = stretch_around((at(a, b), at(c, d)), pointer, 2 * STEP, STEP);
    [from.x, from.y, to.x, to.y].map(|v| v as f64 / STEP as f64)
}

#[test]
fn a_stretch_is_around_the_pointer_and_on_the_grid() {
    assert_eq!(around([2, 0, 12, 0], 640, 30), [5., 0., 7., 0.]);
    assert_eq!(around([12, 0, 2, 0], 640, 30), [7., 0., 5., 0.]);
    assert_eq!(around([3, 9, 3, 1], 300, 360), [3., 5., 3., 3.]);
    // At the ends it is the last stretch.
    assert_eq!(around([2, 0, 12, 0], 200, 0), [2., 0., 4., 0.]);
    assert_eq!(around([2, 0, 12, 0], 1250, 0), [10., 0., 12., 0.]);
    // Of a short wire it is all.
    assert_eq!(around([2, 0, 4, 0], 400, 0), [2., 0., 4., 0.]);
}

#[test]
fn a_wire_that_begins_off_the_grid_is_broken_on_it() {
    let ends = (Point::new(STEP / 2, 0), at(10, 0));
    let (from, to) = stretch_around(ends, at(5, 0), 2 * STEP, STEP);
    assert_eq!((from, to), (at(4, 0), at(6, 0)));
    let ends = (at(10, 0), Point::new(STEP / 2, 0));
    assert_eq!(stretch_around(ends, at(5, 0), 2 * STEP, STEP), (to, from));
}

#[test]
fn a_slanted_wire_is_broken_along_itself() {
    // At 45° each step is on the grid, and two steps of the grid are nearest to one of those.
    assert_eq!(around([0, 0, 6, 6], 340, 360), [3., 3., 4., 4.]);
    // At other angles hardly any place is, so it is the length that counts.
    let (start, end) = (at(0, 0), at(7, 16));
    let (from, to) = stretch_around((start, end), at(4, 8), 2 * STEP, STEP);
    assert!((from.distance(to) / STEP as f64 - 2.).abs() < 0.1);
    assert!(ecad_nets::touches(start, end, from, 1) && ecad_nets::touches(start, end, to, 1));
    let sheet = Small::default().wires(&[[0, 0, 7, 16]]);
    let wire = on(Item::Wire(0));
    let outcome = Command::BreakWire { wire, from, to }
        .on(sheet.open().schematic())
        .unwrap();
    assert_eq!(outcome.schematic.sheets[0].wires.len(), 2);
}

#[test]
fn a_broken_wire_joins_nothing_across_the_gap() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0]]).open();
    let before = joined(h.schematic());
    h.apply(&cut(0, (6, 0), (8, 0))).unwrap();
    assert_eq!(wires(&h), [[2, 0, 6, 0], [8, 0, 12, 0]]);
    assert_ne!(joined(h.schematic()), before);
    h.undo();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
    assert_eq!(joined(h.schematic()), before);
}

#[test]
fn the_end_of_a_wire_or_all_of_it_can_go() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0]]).open();
    h.apply(&cut(0, (4, 0), (2, 0))).unwrap();
    assert_eq!(wires(&h), [[4, 0, 12, 0]]);
    h.apply(&cut(0, (4, 0), (12, 0))).unwrap();
    assert!(wires(&h).is_empty());
}

#[test]
fn a_dot_that_joins_nothing_more_goes() {
    let small = Small::default().wires(&[[0, 0, 5, 0], [5, 0, 10, 0], [5, 0, 5, 6]]);
    let mut h = small.dots(&[(5, 0)]).open();
    h.apply(&cut(2, (5, 0), (5, 2))).unwrap();
    assert!(dots(&h).is_empty());
    assert_eq!(wires(&h), [[0, 0, 10, 0], [5, 2, 5, 6]]);
}

#[test]
fn a_bus_breaks_too_and_a_locked_wire_does_not() {
    let mut h = Small::default().buses(&[[0, 0, 9, 0]]).open();
    h.apply(&cut(0, (3, 0), (5, 0))).unwrap();
    let kinds: Vec<_> = h.schematic().sheets[0].wires.iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [WireKind::Bus; 2]);
    let items = vec![on(Item::Wire(0))];
    h.apply(&Command::Lock { items, locked: true }).unwrap();
    let outcome = h.apply(&cut(0, (0, 0), (1, 0))).unwrap();
    assert!(outcome.change.is_empty());
    assert_eq!(outcome.locked, [on(Item::Wire(0))]);
}

#[test]
fn a_place_beside_the_wire_is_refused() {
    let mut h = two_parts().wires(&[[2, 0, 12, 0]]).open();
    assert!(h.apply(&cut(0, (6, 1), (8, 1))).is_err());
    assert!(h.apply(&cut(0, (6, 0), (6, 0))).is_err());
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
}
