//! Pins that stay open on purpose get their mark, also where the part is on the sheet already.

use std::sync::Arc;

use ecad_arrange::{Join, NewPart, Pin, Request};
use ecad_model::*;

use crate::{draw, parts::*, refusal};

fn unused(pins: &[&str]) -> Request {
    Request {
        unused: pins.iter().map(|pin| Pin::read(pin)).collect(),
        ..Request::default()
    }
}

/// U1 with nothing on its second half, and R1 on its first.
fn half_used() -> Schematic {
    let request = Request {
        parts: vec![NewPart::new(amplifiers(), "U1"), NewPart::new(resistor(), "R1")],
        nets: vec![Join::of(None, &["U1.1", "R1.1"]), Join::of(Some("GND"), &["U1.4"])],
        power: vec![supply("GND", true)],
        ..Request::default()
    };
    draw(&empty(), &request).schematic
}

fn marks(schematic: &Schematic) -> usize {
    schematic.sheets[0].no_connects.len()
}

#[test]
fn pins_of_a_new_part_are_marked() {
    let request = Request {
        parts: vec![NewPart::new(resistor(), "R?")],
        ..unused(&["R?.2"])
    };
    let drawing = draw(&empty(), &request);
    assert_eq!(
        (marks(&drawing.schematic), drawing.marked),
        (1, vec![Pin::read("R?.2")])
    );
}

#[test]
fn pins_of_a_drawn_part_are_marked_and_the_part_stays() {
    let before = half_used();
    let drawing = draw(&before, &unused(&["U1.5", "U1.6", "U1.7"]));
    let after = &drawing.schematic.sheets[0];
    assert_eq!((after.no_connects.len(), drawing.marked.len()), (3, 3));
    let places = |schematic: &Schematic| -> Vec<_> { schematic.sheets[0].symbols.iter().map(|s| s.place).collect() };
    assert_eq!(places(&before), places(&drawing.schematic));
    // Once is enough.
    let again = draw(&drawing.schematic, &unused(&["U1.5", "U1.3"]));
    assert_eq!((marks(&again.schematic), again.marked), (4, vec![Pin::read("U1.3")]));
}

#[test]
fn a_pin_is_cut_and_marked_in_one_go() {
    let request = Request {
        cut: vec![Pin::read("R1.1")],
        ..unused(&["R1.1", "U1.1"])
    };
    let drawing = draw(&half_used(), &request);
    assert_eq!((marks(&drawing.schematic), drawing.marked.len()), (2, 2));
    assert_eq!(joined_to(&drawing.schematic, "R1.1"), ["R1.1"]);
}

/// Else the mark stays behind, on a wire or, once the part is moved, on nothing.
#[test]
fn a_marked_pin_that_is_joined_loses_its_mark() {
    let marked = draw(&half_used(), &unused(&["U1.5", "U1.6"])).schematic;
    let request = Request {
        nets: vec![Join::of(Some("SENSE"), &["U1.5", "R1.2"])],
        ..Request::default()
    };
    let drawing = draw(&marked, &request);
    assert_eq!(marks(&drawing.schematic), 1);
    assert_eq!(joined_to(&drawing.schematic, "U1.5"), ["R1.2", "U1.5"]);
}

#[test]
fn marks_stay_on_a_part_that_is_drawn_again() {
    let marked = draw(&half_used(), &unused(&["U1.5"])).schematic;
    let request = Request {
        again: vec!["U1".into()],
        power: vec![supply("GND", true)],
        ..unused(&["U1.6"])
    };
    let drawing = draw(&marked, &request);
    assert_eq!(
        (marks(&drawing.schematic), drawing.marked),
        (2, vec![Pin::read("U1.6")])
    );
}

#[test]
fn a_pin_that_is_joined_is_refused_with_what_it_is_joined_to() {
    let drawn = half_used();
    let said = |request| refusal(&drawn, &request);
    let end = "so it can't be marked as not connected. Cut it first.";
    assert_eq!(said(unused(&["U1.5", "U1.4"])), format!("U1.4 is on GND, {end}"));
    assert_eq!(said(unused(&["U1.1"])), format!("U1.1 is joined to R1.1, {end}"));
    let again = Request {
        again: vec!["U1".into()],
        power: vec![supply("GND", true)],
        ..unused(&["U1.4"])
    };
    assert_eq!(said(again), format!("U1.4 is on GND, {end}"));
    let both = Request {
        nets: vec![Join::of(None, &["U1.5", "R1.2"])],
        ..unused(&["U1.5"])
    };
    assert_eq!(
        said(both),
        "U1.5 is to be joined too, so it can't be marked as not connected."
    );
    assert!(said(unused(&["U1.99"])).contains("U1.99"));
}

#[test]
fn a_pin_with_a_loose_wire_is_refused() {
    let mut drawn = half_used();
    let mut sheet = Sheet::clone(&drawn.sheets[0]);
    let two = sheet.symbols.iter().find(|s| s.unit == 2).unwrap();
    let start = two.apply(amplifiers().units[1].pins[0].at);
    let wire = Wire {
        start,
        end: start + Point::mm(-2.54, 0.0),
        ..sheet.wires[0].clone()
    };
    Arc::make_mut(&mut sheet.wires).push(wire);
    drawn.sheets = vec![Arc::new(sheet)].into();
    assert!(refusal(&drawn, &unused(&["U1.5"])).starts_with("U1.5 has a wire on it, so"));
}
