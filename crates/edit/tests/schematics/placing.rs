//! Symbols from a library.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_nets::Item;

use super::small::*;

fn place(new: NewSymbol) -> Command {
    Command::Add {
        sheet: 0,
        new: vec![New::Symbol(Box::new(new))],
    }
}

#[test]
fn a_placed_symbol_gets_a_number_and_opens_the_wire_under_it() {
    let mut h = Small::default()
        .part(resistor(), "R1", 20, 20)
        .wires(&[[0, 0, 10, 0]])
        .open();
    h.apply(&place(NewSymbol::new(Arc::new(resistor()), at(5, 0)))).unwrap();
    let sheet = &h.schematic().sheets[0];
    assert_eq!(&*sheet.symbols[1].instances[0].reference, "R2");
    assert_eq!(wires(&h), [[0, 0, 3, 0], [7, 0, 10, 0]]);
    // The same drawing is there once.
    assert_eq!(sheet.library.len(), 1);
}

#[test]
fn fields_turn_with_the_symbol() {
    let mut def = resistor();
    def.properties[1].text.at = at(3, 1);
    let upright = NewSymbol {
        angle: 90.0,
        ..NewSymbol::new(Arc::new(def), at(0, 0))
    };
    let mut h = Small::default().open();
    h.apply(&place(upright)).unwrap();
    let symbol = &h.schematic().sheets[0].symbols[0];
    assert_eq!(
        (symbol.properties[1].text.at, symbol.properties[1].text.angle),
        (at(1, -3), 90.0)
    );
}

#[test]
fn a_part_like_another_says_the_same_under_a_number_of_its_own() {
    let mut h = Small::default().open();
    let first = NewSymbol::new(Arc::new(resistor()), at(0, 0));
    h.apply(&place(first.clone())).unwrap();
    let mut like = h.schematic().sheets[0].symbols[0].properties.clone();
    let value = like.iter_mut().find(|field| &*field.name == "Value").unwrap();
    value.text.text = "10k".into();
    let mut maker = value.clone();
    (maker.name, maker.text.text, maker.text.visible) = ("Maker".into(), "Avery".into(), false);
    like.push(maker);
    h.apply(&place(NewSymbol {
        at: at(9, 0),
        like,
        ..first
    }))
    .unwrap();
    let symbols = &h.schematic().sheets[0].symbols;
    let says = |n: usize, name: &str| {
        let field = symbols[n].properties.iter().find(|field| &*field.name == name);
        field.map(|field| (field.text.text.to_string(), field.text.visible))
    };
    assert_eq!(says(1, "Value").unwrap().0, "10k");
    assert_eq!(says(1, "Maker"), Some(("Avery".into(), false)));
    assert_eq!(says(0, "Maker"), None);
    assert_eq!(&*symbols[1].instances[0].reference, "R2");
}

#[test]
fn units_of_one_part_are_placed_one_by_one() {
    let mut def = resistor();
    let mut second = def.units[0].clone();
    second.unit = 2;
    def.units.push(second);
    let mut h = Small::default().open();
    let first = NewSymbol::new(Arc::new(def), at(0, 0));
    h.apply(&place(first.clone())).unwrap();
    // The next unit joins the part that lacks it.
    h.apply(&place(NewSymbol {
        unit: 2,
        at: at(9, 9),
        ..first.clone()
    }))
    .unwrap();
    h.apply(&place(NewSymbol {
        unit: 2,
        at: at(9, 0),
        ..first.clone()
    }))
    .unwrap();
    let symbols = &h.schematic().sheets[0].symbols;
    let names: Vec<(&str, u32)> = symbols.iter().map(|s| (&*s.instances[0].reference, s.unit)).collect();
    assert_eq!(names, [("R1", 1), ("R1", 2), ("R2", 2)]);
    assert!(h.apply(&place(NewSymbol { unit: 3, ..first })).is_err());
}

#[test]
fn a_part_that_is_dragged_away_from_its_wire_keeps_it() {
    let mut h = Small::default().wires(&[[0, 0, 10, 0]]).open();
    h.apply(&place(NewSymbol::new(Arc::new(resistor()), at(5, 0)))).unwrap();
    h.apply(&drag(&[Item::Symbol(0)], 0, 3)).unwrap();
    assert_eq!(wires(&h), [[0, 3, 3, 3], [7, 3, 10, 3]]);
}

#[test]
fn a_name_that_kicad_cannot_read_is_refused() {
    let mut h = Small::default().open();
    let part = NewSymbol::new(Arc::new(def("4xxx:4xxx:4029", &[("1", 0, 0)])), at(0, 0));
    assert!(h.apply(&place(part)).is_err());
}
