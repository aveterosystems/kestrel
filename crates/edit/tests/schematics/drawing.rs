//! Labels, marks and drawings.

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::{Item, Nets};

use super::small::*;

#[test]
fn everything_that_can_be_drawn_is_there_and_goes_again() {
    let mut h = Small::default().wires(&[[0, 0, 9, 0]]).open();
    let circle = ShapeKind::Circle {
        centre: at(3, 3),
        radius: STEP,
    };
    let shape = SchShape {
        kind: circle,
        width: 0,
        style: LineStyle::Solid,
        fill: SchFill::None,
        colour: None,
        src: None,
    };
    let new = vec![
        New::NoConnect(at(0, 9)),
        New::BusEntry(at(5, 5), at(6, 6)),
        New::Label(label("I/O", 9, 0)),
        New::Drawing(vec![shape]),
        New::Text(text("Note", at(1, 1))),
    ];
    let change = h.apply(&Command::Add { sheet: 0, new }).unwrap().change;
    assert_eq!(change.added.len(), 5);
    let nets = Nets::build(h.schematic());
    // A slash in a name splits no sheets.
    assert_eq!(nets.name(nets.net(0, Item::Wire(0)).unwrap()), "/I{slash}O");
    let items = change.added;
    let undone = h.apply(&Command::Delete { items }).unwrap().change;
    assert_eq!((undone.removed.len(), undone.changed.len()), (5, 0));
}

#[test]
fn a_label_needs_a_name() {
    let mut h = Small::default().open();
    let new = vec![New::Label(label(" ", 0, 0))];
    assert!(matches!(h.apply(&Command::Add { sheet: 0, new }), Err(Error::Unfit(_))));
    assert_eq!(h.version(), 0);
}

#[test]
fn a_wire_being_drawn_has_one_corner() {
    assert_eq!(elbow(at(0, 0), at(5, 2), None), [at(0, 0), at(5, 0), at(5, 2)]);
    assert_eq!(elbow(at(0, 0), at(5, 2), Some(false)), [at(0, 0), at(0, 2), at(5, 2)]);
    assert_eq!(elbow(at(0, 0), at(5, 0), Some(false)), [at(0, 0), at(5, 0)]);
}
