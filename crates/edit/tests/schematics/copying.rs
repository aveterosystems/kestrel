//! Copies, on one sheet and between projects.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_nets::Item;

use super::small::*;

fn references(h: &History) -> Vec<String> {
    h.schematic().sheets[0]
        .symbols
        .iter()
        .map(|s| s.instances[0].reference.to_string())
        .collect()
}

fn paste(clipboard: Clipboard, references: References) -> Command {
    Command::Paste {
        clipboard: Arc::new(clipboard),
        sheet: 0,
        by: at(0, 10),
        references,
    }
}

#[test]
fn copies_get_names_of_their_own() {
    let parts = Small::default()
        .part(resistor(), "R1", 0, 0)
        .part(resistor(), "R2", 10, 0);
    let mut h = parts.wires(&[[2, 0, 8, 0]]).open();
    let all = [Item::Symbol(0), Item::Symbol(1), Item::Wire(0)].map(on);
    let clipboard = Clipboard::copy(h.schematic(), 0, &all).unwrap();
    for (how, names) in [
        (References::Next, ["R3", "R4"]),
        (References::Clear, ["R?", "R?"]),
        (References::Keep, ["R1", "R2"]),
    ] {
        let outcome = h.apply(&paste(clipboard.clone(), how)).unwrap();
        assert_eq!(outcome.change.added.len(), 3);
        assert_eq!(references(&h)[2..], names);
        let symbols = &h.schematic().sheets[0].symbols;
        assert_ne!(symbols[2].uuid, symbols[0].uuid);
        let field = symbols[2].properties.iter().find(|p| &*p.name == "Reference").unwrap();
        assert_eq!(*field.text.text, *names[0]);
        h.undo();
    }
    assert_eq!(wires(&h), [[2, 0, 8, 0]]);
}

#[test]
fn a_copy_knows_what_it_is_a_copy_of_only_at_home() {
    let mut sheet = Small::default().wires(&[[0, 0, 5, 0]]);
    sheet.0.origin = Some(0);
    Arc::make_mut(&mut sheet.0.wires)[0].src = Some(7);
    let mut h = sheet.open();
    let clipboard = Clipboard::copy(h.schematic(), 0, &[on(Item::Wire(0))]).unwrap();
    h.apply(&paste(clipboard.clone(), References::Next)).unwrap();
    assert_eq!(h.schematic().sheets[0].made[..], [Some((0, 7))]);
    let mut other = Small::default().open();
    other.apply(&paste(clipboard, References::Next)).unwrap();
    assert_eq!(other.schematic().sheets[0].made[..], [None]);
}

#[test]
fn drawings_with_one_name_stay_apart() {
    let from = Small::default()
        .part(def("Device:R", &[("1", 0, 0)]), "R1", 0, 0)
        .open();
    let clipboard = Clipboard::copy(from.schematic(), 0, &[on(Item::Symbol(0))]).unwrap();
    let mut h = Small::default().part(resistor(), "R1", 0, 0).open();
    h.apply(&paste(clipboard.clone(), References::Next)).unwrap();
    h.apply(&paste(clipboard, References::Next)).unwrap();
    let sheet = &h.schematic().sheets[0];
    let names: Vec<&str> = sheet.library.iter().map(|d| &*d.id).collect();
    assert_eq!(names, ["Device:R", "R_1"]);
    assert_eq!((sheet.symbols[2].def, &*sheet.symbols[2].id), (Some(1), "Device:R"));
    assert_eq!(references(&h), ["R1", "R2", "R3"]);
}

#[test]
fn units_of_a_copied_part_stay_together() {
    let mut two = def("Device:U", &[("1", 0, 0)]);
    let mut second = two.units[0].clone();
    second.unit = 2;
    two.units.push(second);
    let mut small = Small::default().part(two.clone(), "U1", 0, 0).part(two, "U1", 9, 0);
    let symbols = Arc::make_mut(&mut small.0.symbols);
    (symbols[1].unit, symbols[1].instances[0].unit) = (2, 2);
    let mut h = small.open();
    let items = [Item::Symbol(0), Item::Symbol(1)].map(on).to_vec();
    let command = Command::Duplicate {
        items,
        by: at(0, 5),
        references: References::Next,
    };
    h.apply(&command).unwrap();
    h.apply(&command).unwrap();
    assert_eq!(references(&h), ["U1", "U1", "U2", "U2", "U3", "U3"]);
}
