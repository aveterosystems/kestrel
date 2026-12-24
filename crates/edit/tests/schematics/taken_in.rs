//! Sheets from files that were no part of the project.

use std::path::Path;

use ecad_edit::schematic::*;
use ecad_kicad::{load_schematic, load_sheet, save, write_schematic};
use ecad_model::*;
use ecad_nets::Item;

use super::common::Folder;
use super::small::*;

const LIBRARY: &str = r#"(lib_symbols (symbol "R" (property "Reference" "R" (at 0 0 0)) (symbol "R_1_1"
    (pin passive line (at 0 0 0) (length 1.27) (name "~") (number "1")))))"#;

fn part(path: &str, reference: &str) -> String {
    format!(
        "(symbol (lib_id \"R\") (at 10.16 10.16 0) (unit 1) (uuid \"{reference}\")
           (property \"Reference\" \"{reference}\" (at 0 0 0)) (property \"Value\" \"1k\" (at 0 0 0))
           (instances (project \"other\" (path \"{path}\" (reference \"{reference}\") (unit 1)))))"
    )
}

fn put(path: &Path, uuid: &str, body: &str) {
    let text = format!(
        "(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"{uuid}\") (paper \"A4\") {LIBRARY} {body})"
    );
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn add(name: &str, x: Nm, source: SheetSource) -> Command {
    let sheet = NewSheet {
        on: 0,
        at: at(x, 0),
        size: (10 * STEP, 10 * STEP),
        name: name.into(),
        source,
    };
    Command::AddSheet(Box::new(sheet))
}

#[test]
fn a_sheet_of_another_project_joins_with_those_below_it() {
    let folder = Folder::new("taken");
    let (top, other) = (folder.0.join("top.kicad_sch"), folder.0.join("more/other.kicad_sch"));
    put(&top, "top", &part("/top", "R1"));
    let below = "(sheet (at 50 50) (size 20 20) (uuid \"below\") (property \"Sheetname\" \"below\" (at 0 0 0))
        (property \"Sheetfile\" \"deep.kicad_sch\" (at 0 0 0))
        (instances (project \"other\" (path \"/other\" (page \"7\")))))";
    put(&other, "other", &(part("/other", "R4") + below));
    put(
        &folder.0.join("more/deep.kicad_sch"),
        "deep",
        &part("/other/below", "R5"),
    );

    let mut loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let read = load_sheet(&mut loaded, &other).unwrap();
    history.apply(&add("one", 20, SheetSource::Read(read))).unwrap();
    // The same file again is the same sheet, and an edit of it is kept.
    let first = SheetItem {
        sheet: 1,
        item: Item::Symbol(0),
    };
    let to = Setting::Field {
        name: "Value".into(),
        to: FieldSetting::Value("2k".into()),
    };
    history.apply(&Command::Set { items: vec![first], to }).unwrap();
    let read = load_sheet(&mut loaded, &folder.0.join("more/../more/other.kicad_sch")).unwrap();
    history.apply(&add("two", 40, SheetSource::Read(read))).unwrap();
    history.apply(&Command::Number(Numbering::default())).unwrap();
    assert_eq!((loaded.files.len(), history.schematic().sheets.len()), (3, 3));

    for file in write_schematic(&loaded, history.schematic()).unwrap() {
        save(&file.tree, &file.path).unwrap();
    }
    let read = load_schematic(&top).unwrap().schematic;
    let shown = |s: &Schematic| -> Vec<(String, String, Vec<String>, String)> {
        let uses = s.instances.iter().map(|i| {
            let symbol = &s.sheets[i.sheet].symbols[0];
            let name = symbol.instances.iter().find(|one| one.path == i.path).unwrap();
            let value = ecad_nets::property(&symbol.properties, "Value").unwrap();
            let files = s.sheets[i.sheet].children.iter().map(|c| c.file.to_string());
            (
                i.name.to_string(),
                format!("{} {value}", name.reference),
                files.collect(),
                i.page.to_string(),
            )
        });
        uses.collect()
    };
    let here = shown(&read);
    assert_eq!(here, shown(history.schematic()));
    let names: std::collections::BTreeSet<_> = here.iter().map(|one| &one.1).collect();
    assert_eq!((here.len(), names.len()), (5, 5), "{here:?}");
    assert_eq!(here[1].1.split_once(' ').unwrap().1, "2k");

    // The project it is from has its own names and pages still.
    let theirs = shown(&load_schematic(&other).unwrap().schematic);
    let expected = [("other", "R4 2k", "1"), ("below", "R5 1k", "7")];
    assert_eq!(
        theirs.iter().map(|t| (&*t.0, &*t.1, &*t.3)).collect::<Vec<_>>(),
        expected
    );
}
