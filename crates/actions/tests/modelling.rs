//! Making 3D models for a draft: which footprint gets it, what is said of it, and that all of it goes with the step.

mod common;

use std::{path::Path, sync::Arc};

use common::{board, of, take};
use ecad_actions::Draft;
use ecad_kicad::parse_footprint;
use ecad_model::*;
use ecad_parts::Libraries;
use serde_json::{Value, json};

/// Two pads 5 mm apart with holes of 1 mm, and a body of 10 × 6 mm.
const TWO: &str = r#"(footprint "Two" (version 20260206) (generator "test") (layer "F.Cu")
    (fp_rect (start -5 -3) (end 5 3) (stroke (width 0.1) (type solid)) (fill none) (layer "F.Fab"))
    (fp_rect (start -5.25 -3.25) (end 5.25 3.25) (stroke (width 0.05) (type solid)) (fill none) (layer "F.CrtYd"))
    (pad "1" thru_hole circle (at -2.5 0) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (pad "2" thru_hole circle (at 2.5 0) (size 1.8 1.8) (drill 1) (layers "*.Cu" "*.Mask"))
    (model "${GONE}/Two.step" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))"#;

const LINES: &str = "[1] X datasheet, page 3
[2] assumed: no radius is given
total 10±0.1,6,8 [1]
box black at 0,0,0 size 10,6,8 round 0.3[2] [1]
pins metal straight size 0.6 below 3.5 up 1 [1]";

fn model(footprint: &str, lines: &str) -> Value {
    json!({ "footprint": footprint, "lines": lines })
}

/// A sheet with U1, read as KiCad writes it.
fn schematic() -> Schematic {
    let text = r#"(kicad_sch (version 20260101) (generator "test") (uuid "a") (paper "A4") (lib_symbols)
        (symbol (lib_id "Device:R") (at 0 0 0) (unit 1) (uuid "b")
            (property "Reference" "U1" (at 0 0 0)) (property "Value" "X" (at 0 0 0))
            (property "Footprint" "Lib:Two" (at 0 0 0))))"#;
    let file = std::env::temp_dir().join(format!(
        "modelling-{}-{:?}.kicad_sch",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&file, text).unwrap();
    let read = ecad_kicad::load_schematic(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    read.schematic
}

/// U1 has the footprint on the board and on its sheet, and the library has it.
fn draft() -> Draft {
    let mut board = board();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.library = "Lib:Two".into();
    let mut start = of(board);
    start.schematic = schematic();
    let footprints = |layers: &Arc<Vec<Layer>>, names: &[Arc<str>]| {
        let mut all = LibraryFootprints::default();
        for name in names.iter().filter(|name| &***name == "Lib:Two") {
            let read = parse_footprint(TWO.into(), Path::new("Two"), layers).unwrap();
            all.by_name.insert(name.clone(), Ok(Arc::new(read)));
        }
        all
    };
    start.libraries = Arc::new(Libraries::new(Arc::default, footprints));
    Draft::new(start).unwrap()
}

#[test]
fn a_library_footprint_gets_a_copy_with_the_model_and_its_parts_go_along() {
    let mut draft = draft();
    let done = take(&mut draft, "make_model", model("Lib:Two", LINES)).unwrap();
    assert_eq!(
        done.said,
        "Made a 3D model for Project_parts:Two, 10 of 9.9-10.1, 6 of 6, 8 of 8 mm."
    );
    let left = done.left.join("\n");
    assert!(
        left.contains("New parts have to take Project_parts:Two in place of Lib:Two."),
        "{left}"
    );
    assert!(left.contains("Assumed: no radius is given"), "{left}");
    assert!(done.pictures[0].starts_with(b"\x89PNG"));

    let path = "${KIPRJMOD}/Project_parts.3dshapes/Two.step";
    let part = &draft.board().footprints[0];
    assert_eq!((&*part.library, &*part.models[0].path), ("Project_parts:Two", path));
    assert_eq!(part.pads.len(), 3, "its copper is as it was");
    let symbol = &draft.schematic().sheets[0].symbols[0];
    assert_eq!(
        ecad_nets::property(&symbol.properties, "Footprint"),
        Some("Project_parts:Two")
    );
    let made = &draft.made().all()[0];
    assert!(made.model.as_ref().unwrap().file.starts_with(b"ISO-10303-21;"));
    assert_eq!((&*made.source, made.replaces), ("X datasheet, page 3", false));
    assert_eq!(draft.made().models().len(), 1);

    // Again, to correct it, and on another board.
    let higher = LINES
        .replace("6,8", "6,9")
        .replace("10,6,9 round", "10,6,9 corners 0.5 round");
    take(&mut draft, "make_model", model("Project_parts:Two", &higher)).unwrap();
    assert_eq!(draft.made().all().len(), 1);
    assert!(
        draft.made().all()[0]
            .model
            .as_ref()
            .unwrap()
            .lines
            .contains("corners 0.5")
    );
    assert_eq!(
        draft
            .again(of(draft.from().board.clone()), Default::default())
            .err()
            .map(|_| ()),
        Some(())
    );

    draft.undo().unwrap();
    draft.undo().unwrap();
    assert!(draft.made().is_empty());
    assert_eq!(&*draft.board().footprints[0].library, "Lib:Two");
}

#[test]
fn a_made_footprint_keeps_its_name_and_what_is_wrong_is_said() {
    let mut draft = draft();
    let made = json!({ "style": "drawn", "name": "LGA-2", "source": "Y datasheet, page 9", "body": [3, 2],
                       "pads": "number, x, y, width, height\n1, -1, 0, 0.6, 1\n2, 1, 0, 0.6, 1" });
    take(&mut draft, "make_footprint", made).unwrap();
    let lines = "[1] Y datasheet, page 8
total 3,2,1 [1]
box white at 0,0,0.1 size 3,2,0.9 [1]
pins gold flat size 0.9,0.5,0.1 [1]";
    let wrong = lines
        .replace("total 3,2,1", "total 3,2,1.2")
        .replace("0.9,0.5,0.1", "0.9,2,0.1");
    let wrong = take(&mut draft, "make_model", model("Project_parts:LGA-2", &wrong)).unwrap_err();
    assert!(
        wrong.contains("height is 1.00 mm above the board, and the drawing gives 1.2 mm"),
        "{wrong}"
    );
    assert!(wrong.contains("of the foot at pad 1 is on it"), "{wrong}");
    assert_eq!(draft.steps().len(), 1);
    take(&mut draft, "make_model", model("Project_parts:LGA-2", lines)).unwrap();
    let made = &draft.made().all()[0];
    assert_eq!((&*made.source, draft.made().all().len()), ("Y datasheet, page 9", 1));
    let none = take(&mut draft, "make_model", model("Lib:Other", lines)).unwrap_err();
    assert!(none.starts_with("There is no footprint Lib:Other."), "{none}");
    let asked = take(&mut draft, "make_model", json!({ "footprint": "Lib:Two" })).unwrap();
    assert!(
        asked.said.starts_with("Pads, as number at x,y size x,y: 1 at -2.5,0"),
        "{}",
        asked.said
    );
    assert_eq!(draft.steps().len(), 2);
}
