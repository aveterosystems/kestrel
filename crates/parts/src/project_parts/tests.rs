use std::path::PathBuf;

use ecad_kicad::{KicadFolders, LibraryKind, listed_libraries, parse_footprint, parse_symbols};
use ecad_model::LibraryFootprints;

use super::*;
use crate::{Libraries, plain_layers, read_index, read_symbol};

const FOOTPRINT: &str = r#"(footprint "LGA-2" (version 20241229) (layer "F.Cu") (descr "Two lands") (attr smd)
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask")) (pad "2" smd rect (at 2 0) (size 1 1) (layers "F.Cu")))"#;

fn symbol(name: &str) -> MadePart {
    let text = format!(
        r#"(kicad_symbol_lib (version 20251024) (generator "t") (symbol "{name}"
        (property "Reference" "U") (property "Value" "{name}") (property "Description" "A sensor")
        (symbol "{name}_1_1" (pin input line (at 0 0 0) (length 1) (name "A") (number "[1,2]")))))"#
    );
    let read = parse_symbols(text.clone().into_bytes(), Path::new("made")).unwrap();
    MadePart::symbol(read.with_text(0).unwrap(), &text, "S1 datasheet, page 3").unwrap()
}

fn made() -> MadeParts {
    let read = parse_footprint(FOOTPRINT.into(), Path::new("LGA-2"), &plain_layers()).unwrap();
    let mut made = MadeParts::default();
    made.put(MadePart::footprint("LGA-2", read, "S1 datasheet, page 9").unwrap());
    made.put(symbol("S1"));
    made
}

/// An empty project, removed at the end.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("project-parts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn folders(&self) -> KicadFolders {
        KicadFolders {
            settings: self.0.join("none"),
            shared: self.0.join("none"),
        }
    }

    fn files(&self) -> Vec<String> {
        let all = std::fs::read_dir(&self.0).unwrap().flatten();
        let mut names: Vec<_> = all
            .map(|file| file.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn parts_are_found_before_they_are_in_a_file() {
    let libraries = Arc::new(Libraries::default()).with(made());
    let index = &libraries.search().index;
    let (library, entry) = index.symbol(index.find_symbol("Project_parts:S1").unwrap()).unwrap();
    assert_eq!((&*entry.pins, &*entry.description), ("1 2", "A sensor"));
    assert_eq!(&*read_symbol(library, entry).unwrap().id, "Project_parts:S1");
    assert_eq!(&*index.find_footprint("Project_parts:LGA-2").unwrap().1.pads, "1 2");
    assert_eq!(libraries.search().find("sensor", None, None).places.len(), 1);

    let names = ["Project_parts:LGA-2", "Project_parts:other", "Other:LGA-2"].map(Arc::<str>::from);
    let found: LibraryFootprints = libraries.footprints(&Arc::new(plain_layers()), &names);
    assert_eq!(found.by_name.len(), 1);
    assert_eq!(found.by_name[&names[0]].as_ref().unwrap().footprint.pads.len(), 2);
}

#[test]
fn one_of_the_same_name_takes_its_place() {
    let mut made = made();
    made.put(symbol("S1"));
    made.put(symbol("LGA-2"));
    assert_eq!(made.all().len(), 3);
}

#[test]
fn they_are_written_beside_the_project_and_taken_back() {
    let project = Project::new("written");
    let written = made().write(&project.0, &project.folders()).unwrap();
    let all = [
        "Project_parts.kicad_sym",
        "Project_parts.pretty",
        "fp-lib-table",
        "sym-lib-table",
    ];
    assert_eq!(project.files(), all);
    let index = || read_index(&project.0, &project.folders(), &[], &project.0.join("none/index"));
    let read = index();
    let (library, entry) = read.symbol(read.find_symbol("Project_parts:S1").unwrap()).unwrap();
    let held = read_symbol(library, entry).unwrap();
    let MadeBody::Symbol(symbol, _) = &made().all()[1].body.clone() else {
        panic!("the symbol comes second")
    };
    assert_eq!((&held.id, &held.units), (&symbol.id, &symbol.units));
    assert!(read.find_footprint("Project_parts:LGA-2").is_some());

    written.take_back().unwrap();
    assert!(
        project.files().iter().all(|file| file == "none"),
        "{:?}",
        project.files()
    );
    written.put_again().unwrap();
    assert!(index().find_symbol("Project_parts:S1").is_some());

    // What someone changed since is not touched, and nor is the rest.
    std::fs::write(project.0.join("sym-lib-table"), "(sym_lib_table)").unwrap();
    assert_eq!(written.take_back().unwrap_err(), "sym-lib-table has changed since.");
    assert!(project.0.join("Project_parts.pretty/LGA-2.kicad_mod").exists());
}

#[test]
fn a_second_part_joins_the_first_and_the_same_one_is_refused() {
    let project = Project::new("second");
    made().write(&project.0, &project.folders()).unwrap();
    let held = || std::fs::read(project.0.join("Project_parts.kicad_sym")).unwrap();
    let first = held();
    let mut second = MadeParts::default();
    second.put(symbol("S2"));
    let written = second.write(&project.0, &project.folders()).unwrap();
    assert!(String::from_utf8(held()).unwrap().contains("\"S1\""));
    written.take_back().unwrap();
    assert_eq!(held(), first);

    let mut again = MadeParts::default();
    again.put(symbol("S3"));
    again.put(symbol("S1"));
    let why = again.write(&project.0, &project.folders()).unwrap_err();
    assert_eq!(why, "Project_parts has a symbol S1 already.");
    assert_eq!(held(), first);
}

#[test]
fn a_library_of_that_name_elsewhere_is_in_the_way() {
    let project = Project::new("elsewhere");
    let table =
        r#"(sym_lib_table (lib (name "Project_parts")(type "KiCad")(uri "/other/Mine.kicad_sym")(options "")))"#;
    std::fs::write(project.0.join("sym-lib-table"), table).unwrap();
    assert!(
        made()
            .write(&project.0, &project.folders())
            .unwrap_err()
            .contains("Another library")
    );
    assert_eq!(project.files(), ["sym-lib-table"]);
    let listed = listed_libraries(&project.0, &project.folders(), LibraryKind::Symbols);
    assert_eq!(listed.len(), 1);
}

/// The footprint with a 3D model, which is what is made of it later on.
fn with_model(file: &str, replaces: bool) -> MadeParts {
    let path = MadeParts::model_path("LGA-2");
    let text = FOOTPRINT.trim_end().strip_suffix(')').unwrap();
    let text = format!("{text} (model \"{path}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))");
    let read = parse_footprint(text.into(), Path::new("LGA-2"), &plain_layers()).unwrap();
    let part = MadePart::footprint("LGA-2", read, "S1 datasheet, page 9").unwrap();
    let model = MadeModel {
        path: path.into(),
        file: file.as_bytes().into(),
        lines: String::new(),
    };
    let mut made = MadeParts::default();
    made.put(MadePart {
        model: Some(Arc::new(model)),
        replaces,
        ..part
    });
    made
}

#[test]
fn a_3d_model_is_written_beside_its_footprint_and_taken_back() {
    let project = Project::new("model");
    let model = project.0.join("Project_parts.3dshapes/LGA-2.step");
    let footprint = project.0.join("Project_parts.pretty/LGA-2.kicad_mod");
    let written = with_model("one", false).write(&project.0, &project.folders()).unwrap();
    assert_eq!(std::fs::read(&model).unwrap(), b"one");
    assert!(
        std::fs::read_to_string(&footprint)
            .unwrap()
            .contains("${KIPRJMOD}/Project_parts.3dshapes/LGA-2.step")
    );
    let refused = with_model("two", false)
        .write(&project.0, &project.folders())
        .unwrap_err();
    assert!(refused.contains("already"), "{refused}");
    // One that takes the place of its own, and back to what was there.
    let changed = with_model("two", true).write(&project.0, &project.folders()).unwrap();
    assert_eq!(std::fs::read(&model).unwrap(), b"two");
    changed.take_back().unwrap();
    assert_eq!(std::fs::read(&model).unwrap(), b"one");
    written.take_back().unwrap();
    assert!(!model.parent().unwrap().exists() && !footprint.exists());
    written.put_again().unwrap();
    assert_eq!(std::fs::read(&model).unwrap(), b"one");
    assert_eq!(with_model("one", false).models().len(), 1);
}
