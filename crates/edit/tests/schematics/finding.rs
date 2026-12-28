//! Looking for texts, and putting others in their place.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::Item;

use super::small::*;

fn wanted(text: &str) -> Wanted {
    Wanted {
        text: text.into(),
        ..Wanted::default()
    }
}

fn found(h: &History, wanted: &Wanted) -> Vec<Found> {
    Search::new(wanted).unwrap().on(h.schematic(), None)
}

fn says(h: &History, wanted: &Wanted) -> Vec<String> {
    found(h, wanted).iter().map(|f| f.says.to_string()).collect()
}

fn replace(h: &mut History, wanted: &Wanted, with: &str) -> Outcome {
    let search = Search::new(wanted).unwrap();
    let all = search.on(h.schematic(), None);
    let command = Command::Replace(all.iter().filter_map(|f| search.replaced(f, with)).collect());
    h.apply(&command).unwrap()
}

fn supply() -> SymbolDef {
    SymbolDef {
        power: true,
        ..def("power:VDD", &[("1", 0, 0)])
    }
}

/// A resistor that asks for a hidden maker, a supply, labels, a child sheet with a pin and a note.
fn sheet() -> Small {
    let mut small = Small::default()
        .part(resistor(), "R1", 0, 0)
        .part(supply(), "#PWR01", 0, 5)
        .label("VDD", 0, 9)
        .label("VDD_IO", 0, 12)
        .label("SPI{slash}CLK", 0, 15);
    let mut maker = field("Maker", "Vddtronics");
    maker.text.visible = false;
    Arc::make_mut(&mut small.0.symbols)[0].properties.push(maker);
    Arc::make_mut(&mut small.0.children).push(ChildSheet {
        border: None,
        fill: None,
        uuid: "child".into(),
        name: "Vdd supply".into(),
        file: "vdd.kicad_sch".into(),
        at: at(0, 20),
        size: (10 * STEP, 10 * STEP),
        pins: vec![label("VDD", 0, 22)],
        in_bom: true,
        on_board: true,
        do_not_fit: false,
        properties: vec![field("Sheetname", "Vdd supply"), field("Sheetfile", "vdd.kicad_sch")],
        src: None,
    });
    Arc::make_mut(&mut small.0.texts).push(text("Keep $1 near VDD", at(0, 40)));
    small
}

#[test]
fn every_text_is_looked_in_and_files_are_not() {
    let h = sheet().open();
    let mut all = says(&h, &wanted("vdd"));
    all.sort();
    let shown = ["Keep $1 near VDD", "VDD", "VDD", "VDD", "VDD_IO", "Vdd supply"];
    assert_eq!(all, shown);
    let hidden = Wanted {
        hidden: true,
        ..wanted("vddt")
    };
    assert_eq!(says(&h, &hidden), ["Vddtronics"]);
    assert_eq!(says(&h, &wanted("clk")), ["SPI/CLK"], "as people read it");
    assert!(says(&h, &wanted("#PWR")).is_empty());
    assert!(Search::new(&wanted("")).is_none());
}

#[test]
fn case_words_and_wildcards_narrow_it() {
    let h = sheet().open();
    let count = |w: Wanted| found(&h, &w).len();
    let cased = |text| Wanted {
        match_case: true,
        ..wanted(text)
    };
    assert_eq!((count(cased("Vdd")), count(cased("VDD"))), (1, 5));
    let words = |text| Wanted {
        whole_words: true,
        ..wanted(text)
    };
    // `VDD_IO` is another name.
    assert_eq!(count(words("vdd")), 5);
    let wild = |text| Wanted {
        wildcards: true,
        ..wanted(text)
    };
    assert_eq!(count(wild("vdd")), 3, "the whole text has to fit");
    assert_eq!(count(wild("vdd*")), 5);
    assert_eq!(count(wild("VDD?IO")), 1);
    // Without them they are plain letters, as are all that patterns are made of.
    assert_eq!(count(wanted("vdd*")), 0);
    assert_eq!(count(wanted("$1")), 1);
}

#[test]
fn nets_and_references_can_be_looked_in_alone() {
    let h = sheet().open();
    let nets = Wanted {
        within: Searched::NetNames,
        ..wanted("vdd")
    };
    // The supply, two labels and the pin of the sheet.
    assert_eq!(says(&h, &nets), ["VDD", "VDD", "VDD_IO", "VDD"]);
    let references = Wanted {
        within: Searched::References,
        ..wanted("r")
    };
    assert_eq!(says(&h, &references), ["R1"]);
}

#[test]
fn all_are_replaced_in_one_step() {
    let mut h = sheet().open();
    let wanted = wanted("VDD");
    replace(&mut h, &wanted, "V$1/A");
    let sheet = h.schematic().sheets[0].clone();
    // The name is escaped as files have it, and nothing in it stands for something else.
    assert_eq!(&*sheet.labels[0].text, "V$1{slash}A");
    assert_eq!(&*sheet.labels[1].text, "V$1{slash}A_IO");
    assert_eq!(&*sheet.children[0].pins[0].text, "V$1{slash}A");
    assert_eq!(&*sheet.children[0].name, "V$1/A supply");
    assert_eq!(&*sheet.children[0].file, "vdd.kicad_sch");
    assert_eq!(&*sheet.texts[0].text, "Keep $1 near V$1/A");
    let value = |n: usize| ecad_nets::property(&sheet.symbols[n].properties, "Value").unwrap();
    assert_eq!((value(0), value(1)), ("R", "V$1/A"));
    assert!(found(&h, &wanted).is_empty());
    h.undo().unwrap();
    assert_eq!(found(&h, &wanted).len(), 6);
    assert!(h.undo().is_none());
}

#[test]
fn a_reference_is_replaced_on_its_own_use_of_the_sheet() {
    let mut schematic = Small::default().part(resistor(), "R1", 0, 0).open().schematic().clone();
    let mut second = schematic.instances[0].clone();
    second.path = "/other".into();
    Arc::make_mut(&mut schematic.instances).push(second);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    let instances = &mut Arc::make_mut(&mut sheet.symbols)[0].instances;
    instances.push(SymbolInstance {
        path: "/other".into(),
        reference: "R101".into(),
        ..instances[0].clone()
    });
    let mut h = History::new(schematic);
    assert_eq!(says(&h, &wanted("R1")), ["R1", "R101"]);
    replace(&mut h, &wanted("R10"), "R20");
    assert_eq!(says(&h, &wanted("R")), ["R1", "R", "R201", "R"]);
}

#[test]
fn what_is_locked_stays_and_cells_are_found() {
    let mut small = Small::default().label("CLK", 0, 0);
    let mut table = new_table(1, 2, (STEP, STEP), text("", at(0, 0)).style);
    table.cells.iter_mut().for_each(|cell| cell.text = "CLK".into());
    table.at = at(0, 5);
    small.0.tables = vec![table].into();
    let mut h = small.open();
    let label = found(&h, &wanted("clk"))[0].item;
    assert_eq!(label.item, Item::Label(0));
    let lock = Command::Lock {
        items: vec![label],
        locked: true,
    };
    h.apply(&lock).unwrap();
    let all = found(&h, &wanted("clk"));
    assert_eq!(all.iter().map(|f| f.is_fixed).collect::<Vec<_>>(), [true, false, false]);
    replace(&mut h, &wanted("clk"), "SCK");
    let sheet = &h.schematic().sheets[0];
    assert_eq!(&*sheet.labels[0].text, "CLK");
    assert!(sheet.tables[0].cells.iter().all(|cell| &*cell.text == "SCK"));
}

#[test]
fn a_name_that_would_be_empty_is_refused_and_nothing_changes() {
    let h = sheet().open();
    let search = Search::new(&wanted("VDD")).unwrap();
    let all = search.on(h.schematic(), None);
    let command = Command::Replace(all.iter().filter_map(|f| search.replaced(f, "")).collect());
    assert_eq!(
        command.on(h.schematic()).unwrap_err().to_string(),
        "A label needs a name."
    );
}
