//! Footprints against their library. KiCad 10.0.0 says the same of every one of these.

mod sketch;

use std::path::Path;
use std::sync::Arc;

use ecad_check::drc::{Kind, Progress};
use ecad_kicad::{FootprintFiles, KicadFolders};
use ecad_model::{Board, DesignSettings};
use sketch::*;

/// What the library has.
const PART: &str = r#"(attr smd)
    (fp_text user "old" (at 0 3) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
    (fp_line (start -1 -1) (end 1 -1) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
    (fp_rect (start -2 -1.5) (end 2 1.5) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
    (fp_poly (pts (xy 0 0) (xy 0.3 0) (xy 0.2 0.4)) (stroke (width 0.1) (type solid)) (fill yes) (layer "F.Cu"))
    (pad "1" smd roundrect (at -1 0.2) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (roundrect_rratio 0.25))
    (pad "2" smd rect (at 1 0 90) (size 0.8 0.9) (layers "F.Cu" "F.Mask"))
    (pad "3" thru_hole oval (at 0 1) (size 1 0.6) (drill 0.3) (layers "*.Cu" "*.Mask") (remove_unused_layers yes))
    (pad "" np_thru_hole circle (at 0 -1) (size 0.4 0.4) (drill 0.4) (layers "*.Cu" "*.Mask"))"#;

/// The same on the bottom, as KiCad writes it.
const TURNED: &str = r#"(attr smd)
    (fp_line (start -1 1) (end 1 1) (stroke (width 0.12) (type solid)) (layer "B.SilkS"))
    (fp_rect (start -2 1.5) (end 2 -1.5) (stroke (width 0.05) (type solid)) (fill no) (layer "B.CrtYd"))
    (fp_poly (pts (xy 0 0) (xy 0.3 0) (xy 0.2 -0.4)) (stroke (width 0.1) (type solid)) (fill yes) (layer "B.Cu"))
    (pad "1" smd roundrect (at -1 -0.2 30) (size 0.8 0.9) (layers "B.Cu" "B.Mask") (roundrect_rratio 0.25))
    (pad "2" smd rect (at 1 0 300) (size 0.8 0.9) (layers "B.Cu" "B.Mask"))
    (pad "3" thru_hole oval (at 0 -1 30) (size 1 0.6) (drill 0.3) (layers "*.Cu" "*.Mask") (remove_unused_layers yes))
    (pad "" np_thru_hole circle (at 0 1 30) (size 0.4 0.4) (drill 0.4) (layers "*.Cu" "*.Mask"))"#;

/// What a board may change without a word, and what it may not.
const FINE: [(&str, &str); 7] = [
    // KiCad gives no number to a hole without copper.
    ("(pad \"\"", "(pad \"9\""),
    ("\"old\"", "\"new\""),
    ("(width 0.12)", "(width 0.2)"),
    (
        "(roundrect_rratio 0.25)",
        "(roundrect_rratio 0.25) (clearance 0.3) (solder_mask_margin 0.1)",
    ),
    ("(at -1 0.2)", "(at -1.00001 0.2)"),
    ("(xy 0 0) (xy 0.3 0) (xy 0.2 0.4)", "(xy 0.3 0) (xy 0.2 0.4) (xy 0 0)"),
    ("(attr smd)", "(attr smd exclude_from_bom)"),
];
const CHANGED: [(&str, &str); 18] = [
    (" (remove_unused_layers yes)", ""),
    ("(attr smd)", "(attr through_hole)"),
    ("(attr smd)", "(attr smd allow_soldermask_bridges)"),
    ("(attr smd)", "(attr smd) (net_tie_pad_groups \"1,2\")"),
    ("(start -1 -1) (end 1 -1)", "(start -1 -1) (end 1.1 -1)"),
    (
        "(layer \"F.SilkS\"))\n    (fp_rect",
        "(layer \"F.CrtYd\"))\n    (fp_rect",
    ),
    ("(width 0.1)", "(width 0.2)"),
    ("(xy 0.2 0.4)", "(xy 0.2 0.5)"),
    ("(fill yes)", "(fill no)"),
    ("(pad \"1\"", "(pad \"4\""),
    ("(at -1 0.2)", "(at -1.00002 0.2)"),
    ("(size 0.8 0.9)", "(size 0.9 0.8)"),
    ("(at 1 0 90)", "(at 1 0 45)"),
    ("(roundrect_rratio 0.25)", "(roundrect_rratio 0.2)"),
    ("(roundrect_rratio 0.25)", "(roundrect_rratio 0.25) (die_length 0.5)"),
    ("(drill 0.3)", "(drill 0.4)"),
    (
        "(drill 0.3)",
        "(drill 0.3) (padstack (mode front_inner_back) (layer \"B.Cu\" (shape oval) (size 1.2 0.6)))",
    ),
    ("(layers \"F.Cu\" \"F.Mask\") (r", "(layers \"F.Cu\") (r"),
];

fn placed(library: &str, name: &str, part: &str, (x, y, angle): (usize, usize, u32), layer: &str) -> String {
    format!(
        "(footprint \"{library}:{name}\" (layer \"{layer}\") (at {x} {y} {angle})
        (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\") (effects (font (size 1 1)))) {part})\n"
    )
}

/// A keepout, which a board's file has where it is on the board.
fn area(layer: &str, corners: [(i32, i32); 3]) -> String {
    let corners: String = corners.iter().map(|(x, y)| format!("(xy {x} {y})")).collect();
    format!(
        "(attr smd) (zone (net 0) (net_name \"\") (layer \"{layer}\") (hatch edge 0.5)
        (connect_pads (clearance 0)) (min_thickness 0.25)
        (keepout (tracks not_allowed) (vias allowed) (pads allowed) (copperpour allowed) (footprints allowed))
        (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts {corners})))"
    )
}

/// The project with its library, and with a row of footprints from `parts` of it.
fn project(parts: &[String]) -> Files {
    let files = Files::new("library", &parts.concat(), "", "", "[]");
    let library = files.0.join("own.pretty");
    std::fs::create_dir_all(&library).unwrap();
    for (name, part) in [("R", PART), ("Z", &area("F.Cu", [(0, 0), (2, 0), (2, 1)]))] {
        let text = format!("(footprint \"{name}\" (version 20241229) (generator \"test\") (layer \"F.Cu\") {part})");
        std::fs::write(library.join(format!("{name}.kicad_mod")), text).unwrap();
    }
    let table = "(fp_lib_table (version 7) (lib (name \"own\")(type \"KiCad\")(uri \"${KIPRJMOD}/own.pretty\")\
                 (options \"\")(descr \"\")))";
    std::fs::write(files.0.join("fp-lib-table"), table).unwrap();
    files
}

fn load(files: &Files) -> (Board, DesignSettings) {
    let (board, mut settings) = files.load();
    let nowhere = KicadFolders {
        settings: Path::new("/nowhere").into(),
        shared: Path::new("/nowhere").into(),
    };
    let path = files.0.join("board.kicad_pcb");
    let wanted = board.footprints.iter().map(|f| &f.library);
    let found = FootprintFiles::default().find(&path, &board.layers, wanted, &nowhere, &|| false);
    settings.library_footprints = Some(Arc::new(found.unwrap()));
    (board, settings)
}

fn of_library(checked: &ecad_check::drc::Checked) -> Vec<(Kind, String, usize)> {
    let found = checked.findings().into_iter();
    let found = found.filter(|f| matches!(f.kind, Kind::LibraryMissing | Kind::LibraryMismatch));
    let place = |at: ecad_model::Point| (at.x / 10_000_000) as usize;
    found.map(|f| (f.kind, f.note.unwrap().into(), place(f.at))).collect()
}

#[test]
fn only_changes_that_count_are_told() {
    let row = |changes: &[(&str, &str)], y: usize, angle: u32| {
        let changed = changes.iter().enumerate().map(|(n, (from, to))| {
            assert!(PART.contains(from), "{from}");
            let part = PART.replacen(from, to, 1);
            // Angles of pads are those on the board.
            let part = part.replace("(at 1 0 90)", &format!("(at 1 0 {})", 90 + angle));
            placed("own", "R", &part, (n * 10, y, angle), "F.Cu")
        });
        changed.collect::<Vec<_>>()
    };
    let whole = |found: Vec<String>| {
        let (board, settings) = load(&project(&found));
        of_library(&full(&board, &settings))
    };
    assert_eq!(whole(row(&FINE, 0, 0)), []);
    let found = whole(row(&CHANGED, 20, 0));
    let mismatch = |n: usize| (Kind::LibraryMismatch, "own:R".to_owned(), n);
    assert_eq!(found, (0..CHANGED.len()).map(mismatch).collect::<Vec<_>>());
}

#[test]
fn turned_footprints_are_as_in_the_library() {
    let angled = PART
        .replace("(at -1 0.2)", "(at -1 0.2 30)")
        .replace("(at 0 1)", "(at 0 1 30)");
    let angled = angled.replace("(at 0 -1)", "(at 0 -1 30)");
    let angled = angled.replace("(at 1 0 90)", "(at 1 0 120)");
    let parts = [
        placed("own", "R", &angled, (0, 40, 30), "F.Cu"),
        placed("own", "R", TURNED, (10, 40, 30), "B.Cu"),
        placed(
            "own",
            "R",
            &TURNED.replace("(at -1 -0.2 30)", "(at -1 0.2 30)"),
            (20, 40, 30),
            "B.Cu",
        ),
    ];
    let (board, settings) = load(&project(&parts));
    let found = of_library(&full(&board, &settings));
    assert_eq!(found, [(Kind::LibraryMismatch, "own:R".to_owned(), 2)]);
}

#[test]
fn areas_are_compared_where_they_are_in_the_footprint() {
    let angled = area("F.Cu", [(0, 80), (0, 78), (1, 78)]);
    let turned = area("B.Cu", [(10, 80), (12, 80), (12, 79)]);
    let on_top = area("F.Cu", [(20, 80), (22, 80), (22, 81)]);
    let parts = [
        placed("own", "Z", &angled, (0, 80, 90), "F.Cu"),
        placed("own", "Z", &turned, (10, 80, 0), "B.Cu"),
        placed("own", "Z", &on_top, (20, 80, 0), "F.Cu"),
        placed("own", "Z", &on_top, (30, 80, 0), "F.Cu"),
        placed(
            "own",
            "Z",
            &on_top.replace("(vias allowed)", "(vias not_allowed)"),
            (20, 80, 0),
            "F.Cu",
        ),
    ];
    let (board, settings) = load(&project(&parts));
    let found = of_library(&full(&board, &settings));
    let mismatch = |n: usize| (Kind::LibraryMismatch, "own:Z".to_owned(), n);
    assert_eq!(found, [mismatch(3), mismatch(2)]);
}

#[test]
fn what_no_library_has_is_told_by_name_and_goes_with_the_footprint() {
    let parts = [
        placed("own", "Q", PART, (0, 60, 0), "F.Cu"),
        placed("gone", "R", PART, (10, 60, 0), "F.Cu"),
        placed("own", "R", PART, (20, 60, 0), "F.Cu"),
    ];
    let (mut board, settings) = load(&project(&parts));
    let mut checked = full(&board, &settings);
    let own = (Kind::LibraryMissing, "the library own has no Q".to_owned(), 0);
    let gone = (
        Kind::LibraryMissing,
        "library gone isn't in any library table".to_owned(),
        1,
    );
    assert_eq!(of_library(&checked), [own.clone(), gone]);

    let footprints = Arc::make_mut(&mut board.footprints);
    footprints.remove(1);
    Arc::make_mut(&mut footprints[1]).pads[0].number = "7".into();
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(
        of_library(&checked),
        [own, (Kind::LibraryMismatch, "own:R".to_owned(), 2)]
    );
}
