//! A piece of a circuit with its layout, saved as a block, read again and put on other sheets and boards.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_blocks::*;
use ecad_edit::schematic::{self, References, SheetItem};
use ecad_edit::{Command, History, Item};
use ecad_kicad::{ListedLibrary, LoadedBoard, load_board, load_schematic, new_project};
use ecad_model::*;
use ecad_nets as nets;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-blocks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn library(&self) -> ListedLibrary {
        ListedLibrary {
            name: "Mine".into(),
            path: self.0.join("Mine.kicad_blocks"),
            is_kicads: true,
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Three amplifiers that are joined alike, of which only the first is laid out.
fn amplifiers() -> LoadedBoard {
    let file = "../edit/tests/files/amplifiers.kicad_pcb";
    load_board(&Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap()
}

fn number(board: &Board, name: &str) -> u32 {
    board
        .footprints
        .iter()
        .position(|part| part.reference() == name)
        .unwrap() as u32
}

const LOOK: &str = "(effects (font (size 1.27 1.27)))";

/// A sheet with R7 on a wire between two labels, and a third label apart from them.
fn sheet(folder: &Folder) -> Schematic {
    let id = |n: u32| format!("10000000-0000-4000-8000-{n:012}");
    let label =
        |n: u32, name: &str, x: f64, y: f64| format!("(label \"{name}\" (at {x} {y} 0) {LOOK} (uuid \"{}\"))", id(n));
    let labels = [
        label(2, "IN", 50.8, 50.8),
        label(3, "OUT", 76.2, 50.8),
        label(4, "OTHER", 101.6, 101.6),
    ];
    let text = format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "{0}") (paper "A4")
        (title_block (company "Somebody"))
        (lib_symbols (symbol "Own:R" (in_bom yes) (on_board yes)
            (property "Reference" "R" (at 0 0 0) {LOOK}) (property "Value" "R" (at 0 0 0) {LOOK})
            (symbol "R_1_1" (pin passive line (at 0 0 0) (length 0) (name "~" {LOOK}) (number "1" {LOOK})))))
        (wire (pts (xy 50.8 50.8) (xy 76.2 50.8)) (stroke (width 0) (type default)) (uuid "{1}")) {2}
        (symbol (lib_id "Own:R") (at 63.5 50.8 0) (unit 1) (in_bom yes) (on_board yes) (dnp no) (uuid "{3}")
            (property "Reference" "R7" (at 63.5 48 0) {LOOK}) (property "Value" "10k" (at 63.5 53 0) {LOOK})
            (instances (project "from" (path "/{0}" (reference "R7") (unit 1)))))
        (sheet_instances (path "/" (page "1"))))"#,
        id(0),
        id(1),
        labels.concat(),
        id(5),
    );
    let path = folder.0.join("from.kicad_sch");
    std::fs::write(&path, text).unwrap();
    load_schematic(&path).unwrap().schematic
}

fn library_file(folder: &Folder, ending: &str) -> PathBuf {
    let block = folder.library().path.join("Amplifier.kicad_block");
    block.join(format!("Amplifier.{ending}"))
}

fn labels(schematic: &Schematic) -> BTreeSet<String> {
    let all = schematic.sheets[0].labels.iter();
    all.map(|label| label.text.to_string()).collect()
}

#[test]
fn a_block_comes_back_with_its_circuit_and_its_layout() {
    let folder = Folder::new("back");
    let schematic = sheet(&folder);
    let loaded = amplifiers();
    let board = &loaded.board;
    let parts = ["U1", "R1", "C1"].map(|name| number(board, name));
    let along = with_copper(board, &parts);
    // The track on its own net, and the one to ground that leads to a via beside the parts.
    let count = |is_one: fn(&Item) -> bool| along.iter().filter(|item| is_one(item)).count();
    assert_eq!(count(|item| matches!(item, Item::Footprint(_))), 3);
    assert!(count(|item| matches!(item, Item::Track(_))) >= 1);

    let item = |item| SheetItem { sheet: 0, item };
    use nets::Item::{Label, Symbol, Wire};
    let items = [Wire(0), Label(0), Label(1), Symbol(0)].map(item);
    let about = About {
        description: "Gain of ten".into(),
        ..About::default()
    };
    let new = NewBlock {
        name: "Amplifier",
        about: about.clone(),
        schematic: &schematic,
        instance: 0,
        items: &items,
        layout: Some(Laid {
            loaded: &loaded,
            board,
            items: &along,
        }),
    };
    let library = folder.library();
    save_block(&library.path, &new, false).unwrap();
    assert_eq!(save_block(&library.path, &new, false), Err(NotSaved::Taken));
    // Again without a word on it, it keeps what was said of it.
    let silent = NewBlock {
        about: About::default(),
        ..new
    };
    save_block(&library.path, &silent, true).unwrap();
    let block = std::fs::read_dir(library.path.join("Amplifier.kicad_block")).unwrap();
    assert_eq!(block.count(), 3, "the circuit, the layout and what is said of them");
    let files = std::fs::read_dir(&library.path).unwrap().count();
    assert_eq!(files, 1, "nothing is left beside it");

    let listed = list_blocks(&[library]);
    let [entry] = &listed[..] else { panic!("{listed:?}") };
    assert_eq!((&*entry.name, &entry.about), ("Amplifier", &about));
    assert!(entry.has_circuit && entry.has_layout);
    let content = entry.read().unwrap();
    let text = std::fs::read_to_string(library_file(&folder, "kicad_sch")).unwrap();
    assert!(!text.contains("Somebody"), "the title block stays behind");

    // The circuit goes onto the sheet of another project.
    let other = new_project(&folder.0.join("to")).unwrap();
    let other = load_schematic(&other.with_extension("kicad_sch")).unwrap();
    let mut history = schematic::History::new(other.schematic);
    let paste = schematic::Command::Paste {
        clipboard: Arc::new(content.circuit.unwrap()),
        sheet: 0,
        by: Point::mm(25.4, 0.),
        references: References::Next,
    };
    history.apply(&paste).unwrap();
    assert_eq!(labels(history.schematic()), BTreeSet::from(["IN".into(), "OUT".into()]));
    let on = &history.schematic().sheets[0];
    assert_eq!(on.symbols[0].place.at, Point::mm(88.9, 50.8));
    assert_eq!(&*on.symbols[0].instances[0].reference, "R7");
    assert_eq!(on.library.len(), 1, "the symbol came with it");
    // Once more on the same sheet, it gets the next number.
    history.apply(&paste).unwrap();
    assert_eq!(&*history.schematic().sheets[0].symbols[1].instances[0].reference, "R8");

    // The layout goes onto parts that are joined alike, here those of the board it is from.
    let block = content.layout.unwrap();
    assert_eq!(block.parts().len(), 3);
    let mut history = History::new(board.clone());
    let twins = block.twins_on(board).unwrap();
    let u2 = number(board, "U2");
    let twins: Vec<_> = twins.into_iter().filter(|twin| twin.parts[0] == u2).collect();
    let tracks = board.tracks.len();
    history.apply(&Command::RepeatLayout { block, twins }).unwrap();
    assert!(history.board().tracks.len() > tracks);
}

#[test]
fn what_cannot_be_a_block_is_refused_in_words() {
    assert!(wrong_name("Buck converter 5 V").is_none());
    for name in ["", "  ", " a", "a/b", "a.b", "con:"] {
        assert!(wrong_name(name).is_some(), "{name}");
    }
    let folder = Folder::new("refused");
    let library = folder.library();
    assert!(list_blocks(std::slice::from_ref(&library)).is_empty(), "no folder yet");
    // One that is damaged is listed, and says so when it is read.
    let block = library.path.join("Broken.kicad_block");
    std::fs::create_dir_all(&block).unwrap();
    std::fs::write(block.join("Broken.kicad_sch"), "not a sheet").unwrap();
    std::fs::write(block.join("Broken.json"), "{").unwrap();
    let listed = list_blocks(&[library]);
    assert_eq!(listed[0].about, About::default());
    assert!(listed[0].read().unwrap_err().starts_with("Couldn't read Broken: "));
}
