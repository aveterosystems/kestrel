//! Sheets on sheets.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::Item;

use super::small::*;

pub fn add(name: &str, x: Nm, source: SheetSource) -> Command {
    let sheet = NewSheet {
        on: 0,
        at: at(x, 0),
        size: (10 * STEP, 10 * STEP),
        name: name.into(),
        source,
    };
    Command::AddSheet(Box::new(sheet))
}

fn uses(h: &History) -> Vec<(usize, &str, &str)> {
    h.schematic()
        .instances
        .iter()
        .map(|i| (i.sheet, &*i.name, &*i.page))
        .collect()
}

/// The references of the only symbol on the second sheet, one for each use.
fn names(h: &History) -> Vec<&str> {
    let symbols = &h.schematic().sheets[1].symbols;
    symbols[0].instances.iter().map(|i| &*i.reference).collect()
}

/// A sheet that is used twice, with one part on it.
fn twice() -> History {
    let mut h = Small::default().part(resistor(), "R1", 0, 30).open();
    h.apply(&add("one", 0, SheetSource::New("part.kicad_sch".into())))
        .unwrap();
    let part = NewSymbol::new(Arc::new(resistor()), at(0, 0));
    h.apply(&Command::Add {
        sheet: 1,
        new: vec![New::Symbol(Box::new(part))],
    })
    .unwrap();
    h.apply(&add("two", 20, SheetSource::Known(1))).unwrap();
    h
}

#[test]
fn a_sheet_used_twice_has_references_for_both() {
    let mut h = twice();
    assert_eq!(uses(&h), [(0, "top", "1"), (1, "one", "2"), (1, "two", "3")]);
    assert_eq!(names(&h), ["R2", "R?"]);
    h.apply(&Command::Number(Numbering::default())).unwrap();
    assert_eq!(names(&h), ["R2", "R3"]);
    // Changing one use leaves the other.
    let items = vec![SheetItem {
        sheet: 1,
        item: Item::Symbol(0),
    }];
    let to = Setting::Reference {
        to: "R9".into(),
        on: Some(2),
    };
    h.apply(&Command::Set { items, to }).unwrap();
    assert_eq!(names(&h), ["R2", "R9"]);
    // Without the first use the symbol says what it is in the other.
    h.apply(&Command::Delete {
        items: vec![on(Item::Sheet(0))],
    })
    .unwrap();
    assert_eq!(uses(&h), [(0, "top", "1"), (1, "two", "3")]);
    assert_eq!(names(&h), ["R9"]);
    assert_eq!(
        ecad_nets::property(&h.schematic().sheets[1].symbols[0].properties, "Reference"),
        Some("R9")
    );
    h.undo();
    assert_eq!(names(&h), ["R2", "R9"]);
}

#[test]
fn a_copied_sheet_is_one_more_use_with_numbers_of_its_own() {
    let mut h = twice();
    let items = vec![on(Item::Sheet(0))];
    h.apply(&Command::Duplicate {
        items,
        by: at(0, 40),
        references: References::Next,
    })
    .unwrap();
    assert_eq!(uses(&h)[3].1, "one1");
    assert_eq!(names(&h), ["R2", "R?", "R3"]);
}

#[test]
fn a_sheet_cannot_hold_itself() {
    let mut h = twice();
    let sheet = NewSheet {
        on: 1,
        at: at(0, 0),
        size: (STEP, STEP),
        name: "again".into(),
        source: SheetSource::Known(0),
    };
    assert!(h.apply(&Command::AddSheet(Box::new(sheet))).is_err());
}

#[test]
fn a_renamed_file_is_renamed_wherever_it_is_used() {
    let mut h = twice();
    let rename = |file: &str| Command::RenameFile {
        sheet: 1,
        file: file.into(),
    };
    h.apply(&rename("parts/new.kicad_sch")).unwrap();
    let files: Vec<&str> = h.schematic().sheets[0].children.iter().map(|c| &*c.file).collect();
    assert_eq!(files, ["parts/new.kicad_sch"; 2]);
    for wrong in ["top.kicad_sch", "new", "../x", "/a.kicad_sch"] {
        assert!(h.apply(&rename(wrong)).is_err(), "{wrong}");
    }
}

#[test]
fn pages_and_names_of_sheets_change() {
    let mut h = twice();
    h.apply(&Command::SetPage {
        instance: 2,
        page: "A".into(),
    })
    .unwrap();
    let to = Setting::Field {
        name: "Sheetname".into(),
        to: FieldSetting::Value("first".into()),
    };
    h.apply(&Command::Set {
        items: vec![on(Item::Sheet(0))],
        to,
    })
    .unwrap();
    assert_eq!(uses(&h), [(0, "top", "1"), (1, "first", "2"), (1, "two", "A")]);
}

#[test]
fn pins_stay_on_the_edge_of_their_sheet() {
    let mut h = twice();
    let pin = Label {
        kind: LabelKind::Hierarchical(PortShape::Input),
        ..label("IN", 8, 4)
    };
    h.apply(&Command::Add {
        sheet: 0,
        new: vec![New::SheetPin { child: 0, pin }],
    })
    .unwrap();
    let place = |h: &History| h.schematic().sheets[0].children[0].pins[0].at;
    assert_eq!(place(&h), at(10, 4));
    let wire = New::Wire {
        kind: WireKind::Wire,
        path: vec![at(10, 4), at(15, 4)],
    };
    h.apply(&Command::Add {
        sheet: 0,
        new: vec![wire],
    })
    .unwrap();
    h.apply(&drag(&[Item::SheetPin(0, 0)], 1, 3)).unwrap();
    assert_eq!((place(&h), wires(&h)), (at(10, 7), vec![[10, 7, 15, 7]]));
    h.apply(&drag(&[Item::Sheet(0)], 2, -2)).unwrap();
    assert_eq!((place(&h), wires(&h)), (at(12, 5), vec![[12, 5, 15, 5]]));
}
