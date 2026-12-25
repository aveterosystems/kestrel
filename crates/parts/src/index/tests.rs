use std::path::{Path, PathBuf};

use ecad_kicad::{KicadFolders, LibraryKind, ListedLibrary};

use super::*;
use crate::read_symbol;

const TIMERS: &str = r#"(kicad_symbol_lib (version 20251024) (generator "t")
  (symbol "BASE" (property "Reference" "U") (property "Value" "BASE") (property "Footprint" "Package_SO:SO-8")
    (property "Datasheet" "~") (property "Description" "A timer") (property "ki_keywords" "clock pulse")
    (property "ki_fp_filters" "SO*  DIP*")
    (symbol "BASE_1_1" (pin input line (at 0 0 0) (length 1) (name "A") (number "1"))
      (pin power_in line (at 0 0 0) (length 1) (hide yes) (name "V") (number "[2-3]"))))
  (symbol "FAST" (extends "BASE") (property "Value" "FAST") (property "Footprint" "")
    (property "Description" "A fast timer"))
  (symbol "LOST" (extends "NOBODY") (property "Description" "Lost")))"#;

/// A folder with KiCad settings of its own, removed at the end.
struct Trial(PathBuf);

impl Trial {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("parts-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("settings")).unwrap();
        std::fs::create_dir_all(folder.join("project")).unwrap();
        std::fs::create_dir_all(folder.join("own.pretty")).unwrap();
        Self(folder)
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).unwrap();
    }

    fn read(&self, own: &[(LibraryKind, ListedLibrary)]) -> Index {
        let folders = KicadFolders {
            settings: self.0.join("settings"),
            shared: self.0.join("none"),
        };
        read_index(&self.0.join("project"), &folders, own, &self.kept())
    }

    /// The path of a file as a table of libraries has it, which is with `/` on Windows too.
    fn listed(&self, file: &str) -> String {
        self.0.join(file).to_string_lossy().replace('\\', "/")
    }

    fn kept(&self) -> PathBuf {
        self.0.join("cache/index.json")
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(index: &Index) -> Vec<String> {
    let symbols = index.symbols.iter().flat_map(|l| l.symbols.iter().map(|s| l.id(s)));
    symbols
        .chain(
            index
                .footprints
                .iter()
                .flat_map(|l| l.footprints.iter().map(|f| l.id(f))),
        )
        .collect()
}

#[test]
fn what_symbols_take_over_and_say_themselves_is_indexed_and_read_back() {
    let trial = Trial::new("symbols");
    trial.write("Timer.kicad_sym", TIMERS);
    let path = trial.listed("Timer.kicad_sym");
    trial.write(
        "settings/sym-lib-table",
        &format!(r#"(sym_lib_table (lib (name "Clocks")(type "KiCad")(uri "{path}")))"#),
    );
    for _ in 0..2 {
        // The second time from the file of the index.
        let index = trial.read(&[]);
        assert_eq!(names(&index), ["Clocks:BASE", "Clocks:FAST", "Clocks:LOST"]);
        let (library, fast) = index.symbol(index.find_symbol("Clocks:FAST").unwrap()).unwrap();
        let said = [
            &fast.description,
            &fast.footprint,
            &fast.keywords,
            &fast.filters,
            &fast.pins,
            &fast.datasheet,
        ];
        let wanted = [
            "A fast timer",
            "Package_SO:SO-8",
            "clock pulse",
            "SO*  DIP*",
            "1 2 3",
            "",
        ];
        assert_eq!(said.map(|said| &**said), wanted);
        assert_eq!((&*fast.reference, fast.is_power, fast.spans.len()), ("U", false, 2));
        let read = read_symbol(library, fast).unwrap();
        assert_eq!((&*read.id, read.units[0].pins.len()), ("Clocks:FAST", 2));
        assert!(read.written.unwrap().text.contains("A fast timer"));
    }
    assert!(trial.kept().exists());
    // A file that changed after the index was made is read as a whole.
    let index = trial.read(&[]);
    trial.write("Timer.kicad_sym", &TIMERS.replacen("(symbol", "\n\n\n(symbol", 1));
    let (library, fast) = index.symbol(SymbolPlace(0, 1)).unwrap();
    assert_eq!(&*read_symbol(library, fast).unwrap().id, "Clocks:FAST");
}

#[test]
fn damaged_missing_and_foreign_libraries_are_named_and_the_others_read() {
    let trial = Trial::new("damaged");
    trial.write(
        "own.pretty/R.kicad_mod",
        r#"(footprint "x" (descr "A resistor") (tags "r") (pad "1" smd) (pad "1" smd) (pad "" smd) (pad "2" smd))"#,
    );
    trial.write("own.pretty/bad.kicad_mod", "nothing");
    trial.write("bad.kicad_sym", "(kicad_pcb)");
    let row = |name: &str, kind: &str, path: &str| format!(r#"(lib (name "{name}")(type "{kind}")(uri "{path}"))"#);
    let symbols = [
        row("bad", "KiCad", &trial.listed("bad.kicad_sym")),
        row("gone", "KiCad", "/nowhere"),
        row("db", "Database", "/x"),
    ];
    trial.write(
        "project/sym-lib-table",
        &format!("(sym_lib_table {})", symbols.concat()),
    );
    trial.write(
        "project/fp-lib-table",
        &format!("(fp_lib_table {})", row("own", "KiCad", &trial.listed("own.pretty"))),
    );
    let mut index = trial.read(&[]);
    assert_eq!(names(&index), ["own:R"]);
    let resistor = &index.footprints[0].footprints[0];
    assert_eq!(
        (&*resistor.description, &*resistor.tags, &*resistor.pads),
        ("A resistor", "r", "1 2")
    );
    index.notes.sort();
    assert_eq!(index.notes.len(), 4, "{:?}", index.notes);
    assert!(index.notes[0].starts_with("bad: ") && index.notes[0].ends_with("is not a KiCad symbol library."));
    assert_eq!(index.notes[1], "db is in a format that cannot be read.");
    assert_eq!(index.notes[2], "gone was not found at /nowhere.");
    assert!(index.notes[3].starts_with("own: "));
}

#[test]
fn a_changed_library_is_read_again_and_a_damaged_index_is_made_anew() {
    let trial = Trial::new("changes");
    let own = |path: &Path| ListedLibrary {
        name: "own".into(),
        path: path.to_owned(),
        is_kicads: true,
    };
    let own = [(LibraryKind::Footprints, own(&trial.0.join("own.pretty")))];
    trial.write("own.pretty/A.kicad_mod", "(footprint \"A\")");
    assert_eq!(names(&trial.read(&own)), ["own:A"]);
    trial.write("own.pretty/B.kicad_mod", "(footprint \"B\")");
    assert_eq!(names(&trial.read(&own)), ["own:A", "own:B"]);
    trial.write("cache/index.json", "{\"version\":1,");
    assert_eq!(names(&trial.read(&own)), ["own:A", "own:B"]);
    assert!(std::fs::read_to_string(trial.kept()).unwrap().contains("\"B\""));
    let none = trial.read(&[]);
    assert!(names(&none).is_empty() && none.notes.is_empty());
}
