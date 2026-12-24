//! Edited files of older versions, which stay in the words of their version.

use std::path::Path;
use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_kicad::{LoadedSchematic, load_schematic, save, write_schematic};
use ecad_model::*;
use ecad_nets::{Item, property};

use super::common::Folder;
use super::small::{at, on, resistor};

/// KiCad 6: what each part is called stands in lists at the end, and a hidden pin names the net of a power symbol.
const TOP: &str = r##"(kicad_sch (version 20211123) (generator eeschema)
  (uuid top)
  (paper "A4")
  (lib_symbols
    (symbol "power:GND" (power) (pin_names (offset 0)) (in_bom yes) (on_board yes)
      (property "Reference" "#PWR" (id 0) (at 0 0 0))
      (property "Value" "GND" (id 1) (at 0 0 0))
      (symbol "GND_1_1"
        (pin power_in line (at 0 0 270) (length 0) hide (name "GND" (effects (font (size 1.27 1.27))))
          (number "1" (effects (font (size 1.27 1.27))))))))
  (symbol (lib_id "power:GND") (at 25.4 25.4 0) (unit 1) (in_bom yes) (on_board yes) (uuid one)
    (property "Reference" "#PWR01" (id 0) (at 25.4 31.75 0))
    (property "Value" "GND" (id 1) (at 25.4 29.21 0))
    (pin "1" (uuid p1)))
  (symbol (lib_id "power:GND") (at 50.8 25.4 0) (unit 1) (in_bom yes) (on_board yes) (uuid two)
    (property "Reference" "#PWR02" (id 0) (at 50.8 31.75 0))
    (property "Value" "GND" (id 1) (at 50.8 29.21 0))
    (pin "1" (uuid p2)))
  (sheet_instances (path "/" (page "1")))
  (symbol_instances
    (path "/one" (reference "#PWR01") (unit 1) (value "GND") (footprint ""))
    (path "/two" (reference "#PWR02") (unit 1) (value "GND") (footprint ""))))
"##;

fn saved(path: &Path, loaded: &LoadedSchematic, edited: &Schematic) -> Schematic {
    for file in write_schematic(loaded, edited).unwrap() {
        save(&file.tree, &file.path).unwrap();
    }
    load_schematic(path).unwrap().schematic
}

fn shown(s: &Schematic) -> Vec<(&str, &str, bool)> {
    let symbols = s.sheets[0].symbols.iter();
    let value = |y: &'_ Symbol| property(&y.properties, "Value").map(str::len);
    assert!(symbols.clone().all(|y| value(y).is_some()));
    symbols
        .map(|y| {
            (
                &*y.instances[0].reference,
                property(&y.properties, "Value").unwrap(),
                y.do_not_fit,
            )
        })
        .collect()
}

#[test]
fn a_file_of_kicad_6_is_edited_in_its_own_words() {
    let folder = Folder::new("old");
    let path = folder.0.join("top.kicad_sch");
    std::fs::write(&path, TOP).unwrap();
    let loaded = load_schematic(&path).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let set = |items: Vec<SheetItem>, to: Setting| Command::Set { items, to };
    let value = |to: &str| Setting::Field {
        name: "Value".into(),
        to: FieldSetting::Value(to.into()),
    };
    history.apply(&set(vec![on(Item::Symbol(1))], value("AGND"))).unwrap();
    let part = NewSymbol::new(Arc::new(resistor()), at(60, 20));
    let new = vec![New::Symbol(Box::new(part))];
    history.apply(&Command::Add { sheet: 0, new }).unwrap();
    history
        .apply(&set(vec![on(Item::Symbol(2))], Setting::DoNotFit(true)))
        .unwrap();

    let expected = [("#PWR01", "GND", false), ("#PWR02", "AGND", false), ("R1", "R", true)];
    assert_eq!(shown(history.schematic()), expected);
    let read = saved(&path, &loaded, history.schematic());
    assert_eq!(shown(&read), expected);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("(version 20211123)") && text.contains("(lib_name \"GND_1\")"),
        "{text}"
    );
    // The part that nothing changed is as it was written.
    let (_, first) = TOP.split_once("(symbol (lib_id").unwrap();
    let (first, _) = first.split_once("(symbol").unwrap();
    assert!(text.contains(first), "{text}");
}
