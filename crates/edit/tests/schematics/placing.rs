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
fn what_a_library_says_of_a_symbol_is_no_field_of_the_part() {
    let mut def = resistor();
    let mut filters = def.properties[1].clone();
    filters.name = "ki_fp_filters".into();
    def.properties.push(filters);
    let mut h = Small::default().open();
    h.apply(&place(NewSymbol::new(Arc::new(def), at(0, 0)))).unwrap();
    let sheet = &h.schematic().sheets[0];
    assert!(sheet.symbols[0].properties.iter().all(|p| !p.name.starts_with("ki_")));
    // The copy of the library symbol keeps it.
    assert!(sheet.library[0].properties.iter().any(|p| &*p.name == "ki_fp_filters"));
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

#[test]
fn a_chosen_footprint_is_the_parts_own_and_not_its_drawings() {
    let mut def = resistor();
    let mut field = def.properties[0].clone();
    (field.name, field.text.text) = ("Footprint".into(), "".into());
    def.properties.push(field);
    let def = Arc::new(def);
    let mut h = Small::default().open();
    for (x, footprint) in [
        (0, Some("Small:R_0402".into())),
        (9, Some("Small:R_0603".into())),
        (18, None),
    ] {
        h.apply(&place(NewSymbol {
            footprint,
            ..NewSymbol::new(def.clone(), at(x, 0))
        }))
        .unwrap();
    }
    let sheet = &h.schematic().sheets[0];
    let footprints: Vec<&str> = sheet
        .symbols
        .iter()
        .map(|s| &*s.properties.last().unwrap().text.text)
        .collect();
    assert_eq!(footprints, ["Small:R_0402", "Small:R_0603", ""]);
    assert_eq!(sheet.library.len(), 1);
}
