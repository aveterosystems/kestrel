use std::fs;
use std::path::{Path, PathBuf};

use ecad_kicad::{KicadFolders, load_symbols};

use super::*;
use crate::import::written::{Written, zip};
use crate::{NewPart, Supplied};

/// A folder that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-own-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn own(&self) -> OwnLibrary {
        OwnLibrary::in_folder(&self.0.join("own"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn part(folder: &Folder, value: &str, solid: &[u8]) -> NewPart {
    let symbol = format!(
        r#"(kicad_symbol_lib (version 20211014) (symbol "A" (property "Reference" "U" (id 0) (at 0 0 0))
        (property "Value" "{value}" (id 1) (at 0 0 0)) (symbol "A_1_1" (pin input line (at 0 0 0) (length 2) (name "~") (number "1")))))"#
    );
    let footprint =
        r#"(footprint "SO8" (version 20221018) (layer "F.Cu") (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu")))"#;
    let files = [
        Written::packed("a.kicad_sym", symbol.as_bytes()),
        Written::packed("SO8.kicad_mod", footprint.as_bytes()),
        Written::plain("a.step", solid),
    ];
    let file = folder.0.join("a.zip");
    fs::write(&file, zip(&files)).unwrap();
    let supplied = Supplied::read(&file).unwrap();
    supplied.part(0, supplied.footprint_for(0), 0).unwrap()
}

#[test]
fn a_part_is_added_once_and_only_replaced_when_told_to() {
    let folder = Folder::new("add");
    let own = folder.own();
    own.add(&part(&folder, "one", b"solid"), false).unwrap();
    let value = || {
        let read = load_symbols(&own.symbols).unwrap();
        assert_eq!(read.symbols.len(), 1);
        let said = |name: &str| {
            let mut all = read.symbols[0].properties.iter();
            all.find(|property| &*property.name == name)
                .unwrap()
                .text
                .text
                .to_string()
        };
        assert_eq!(said("Footprint"), "My_parts:SO8");
        // Older files have `~` for a name that is empty.
        assert_eq!(&*read.symbols[0].units[0].pins[0].name, "");
        said("Value")
    };
    assert_eq!(value(), "one");
    let footprint = load_footprint(&own);
    let model = own.models.join("a.step");
    assert_eq!(Path::new(&*footprint.models[0].path), model);
    assert_eq!(fs::read(&model).unwrap(), b"solid");
    let other = part(&folder, "two", b"other");
    let taken = NotAdded::Taken(vec!["the symbol A".into(), "the 3D model a.step".into()]);
    assert_eq!(own.add(&other, false), Err(taken));
    assert_eq!((value(), fs::read(&model).unwrap()), ("one".into(), b"solid".to_vec()));
    own.add(&other, true).unwrap();
    assert_eq!((value(), fs::read(&model).unwrap()), ("two".into(), b"other".to_vec()));
}

fn load_footprint(own: &OwnLibrary) -> ecad_model::Footprint {
    let file = own.footprints.join("SO8.kicad_mod");
    ecad_kicad::load_footprint(&file, &crate::plain_layers())
        .unwrap()
        .footprint
}

#[test]
fn a_damaged_library_is_left_alone() {
    let folder = Folder::new("damaged");
    let own = folder.own();
    fs::create_dir_all(own.symbols.parent().unwrap()).unwrap();
    let torn = "(kicad_symbol_lib (version 20251024) (symbol \"B\"";
    fs::write(&own.symbols, torn).unwrap();
    assert!(matches!(
        own.add(&part(&folder, "one", b""), true),
        Err(NotAdded::Failed(_))
    ));
    assert_eq!(fs::read_to_string(&own.symbols).unwrap(), torn);
    assert!(!own.footprints.exists());
}

const TABLE: &str = "(sym_lib_table\n  (version 7)\n  (lib (name \"Odd one\")(type \"KiCad\")(uri \"${X}/a.kicad_sym\")(options \"\")(descr \"é\"))\n)\n";

#[test]
fn kicads_lists_get_one_line_more_and_a_copy_stays() {
    let folder = Folder::new("tables");
    let own = folder.own();
    let folders = KicadFolders {
        settings: folder.0.clone(),
        shared: folder.0.join("shared"),
    };
    assert_eq!(own.listing(&folders), Listing::NoKicad);
    let (symbols, footprints) = (folder.0.join("sym-lib-table"), folder.0.join("fp-lib-table"));
    fs::write(&symbols, TABLE).unwrap();
    fs::write(&footprints, TABLE.replace("sym_", "fp_")).unwrap();
    assert_eq!(own.listing(&folders), Listing::Missing);
    let copies = own.list_in_kicad(&folders).unwrap();
    assert_eq!(copies.len(), 2);
    assert_eq!(fs::read_to_string(&copies[0]).unwrap(), TABLE);
    assert_eq!(own.listing(&folders), Listing::Listed);
    let now = fs::read_to_string(&symbols).unwrap();
    let (new, old): (Vec<_>, Vec<_>) = now.lines().partition(|line| line.contains("My_parts"));
    assert_eq!((new.len(), old.join("\n") + "\n"), (1, TABLE.to_owned()));
    // Again changes nothing.
    assert!(own.list_in_kicad(&folders).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&symbols).unwrap(), now);
}

#[test]
fn blocks_have_a_list_of_their_own() {
    let folder = Folder::new("blocks");
    let own = folder.own();
    let folders = KicadFolders {
        settings: folder.0.clone(),
        shared: folder.0.join("shared"),
    };
    assert_eq!(own.listing_of_blocks(&folders), Listing::NoKicad);
    let table = folder.0.join("design-block-lib-table");
    // As KiCad 10 makes it.
    fs::write(&table, "(design_block_lib_table\n  (version 7)\n)\n").unwrap();
    assert_eq!(own.listing_of_blocks(&folders), Listing::Missing);
    assert_eq!(own.list_blocks_in_kicad(&folders).unwrap().len(), 1);
    assert_eq!(own.listing_of_blocks(&folders), Listing::Listed);
    assert!(fs::read_to_string(&table).unwrap().contains("(name \"My_blocks\")"));
}

#[test]
fn a_list_that_is_damaged_or_has_the_name_is_left_alone() {
    let folder = Folder::new("refused");
    let folders = KicadFolders {
        settings: folder.0.clone(),
        shared: folder.0.join("shared"),
    };
    let (symbols, footprints) = (folder.0.join("sym-lib-table"), folder.0.join("fp-lib-table"));
    fs::write(&symbols, TABLE).unwrap();
    let taken = TABLE.replace("sym_", "fp_").replace("Odd one", "My_parts");
    for (other, why) in [(&*taken, "another library"), ("(fp_lib_table (lib", "damaged")] {
        fs::write(&footprints, other).unwrap();
        assert!(folder.own().list_in_kicad(&folders).unwrap_err().contains(why));
        assert_eq!(fs::read_to_string(&symbols).unwrap(), TABLE);
        assert_eq!(fs::read_to_string(&footprints).unwrap(), other);
    }
}
