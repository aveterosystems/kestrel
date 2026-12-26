//! Updating small schematics from their boards.

use ecad_check::parity::{Match, compare};
use ecad_edit::schematic::History;
use ecad_kicad::KicadFolders;
use ecad_model::*;
use ecad_nets::Nets;
use ecad_update::{Kind, Proposal, back};

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod project;
#[path = "../../check/tests/small/mod.rs"]
mod small;
use common::Folder;
use project::Project;
use small::{Placed, label, property, symbol};

/// A footprint with one pad for each of `nets`, numbered from 1, linked to the symbol `link`.
fn footprint(library: &str, reference: &str, value: &str, link: &str, nets: &[&str]) -> String {
    let pads: String = (1..)
        .zip(nets)
        .map(|(n, net)| {
            format!(
                "(pad \"{n}\" smd rect (at {n} 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"{net}\") (uuid \"p{n}\"))"
            )
        })
        .collect();
    format!(
        "(footprint \"{library}\" (layer \"F.Cu\") (uuid \"f{reference}\") (at 10 10) (path \"/{link}\")
          (property \"Reference\" \"{reference}\" (at 0 0 0) (layer \"F.SilkS\"))
          (property \"Value\" \"{value}\" (at 0 0 0) (layer \"F.Fab\")) {pads})"
    )
}

fn open(folder: &Folder, sheet: &[String], items: &[String]) -> Project {
    small::schematic_in(folder, sheet);
    let layers = "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (1 \"F.Mask\" user) (5 \"F.SilkS\" user) \
                  (35 \"F.Fab\" user))";
    let board = format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") {layers} {})",
        items.concat()
    );
    std::fs::write(folder.0.join("t.kicad_pcb"), board).unwrap();
    let none = folder.0.join("none");
    let folders = KicadFolders {
        settings: none.clone(),
        shared: none,
    };
    Project::open(&folder.0.join("t.kicad_pcb"), folders)
}

fn proposals(schematic: &Schematic, board: &Board) -> Vec<Proposal> {
    let differences = compare(schematic, &Nets::build(schematic), board, Match::Links);
    back::list(differences, schematic, board)
}

/// Makes the changes that `wanted` picks, as one step.
fn carry_out(history: &mut History, board: &Board, wanted: impl Fn(&Proposal) -> bool) -> usize {
    let all = proposals(history.schematic(), board);
    let accepted: Vec<Proposal> = all.into_iter().filter(|p| p.obstacle.is_none() && wanted(p)).collect();
    let outcomes = back::plan(history.schematic(), &accepted).unwrap();
    history.apply_as_one(&outcomes, "Update schematic from board");
    accepted.len()
}

fn reference_of(schematic: &Schematic, uuid: &str) -> String {
    let symbol = schematic.sheets[0].symbols.iter().find(|s| &*s.uuid == uuid).unwrap();
    symbol.instances[0].reference.to_string()
}

fn field(schematic: &Schematic, uuid: &str, name: &str) -> String {
    let symbol = schematic.sheets[0].symbols.iter().find(|s| &*s.uuid == uuid).unwrap();
    let field = symbol.properties.iter().find(|p| &*p.name == name);
    field.map_or(String::new(), |p| p.text.text.to_string())
}

/// R1 and R2 from A to B, each on its own pads.
fn resistors() -> Vec<String> {
    let r = |reference, y| {
        symbol(&Placed {
            id: "R",
            reference,
            at: (50.8, y),
            unit: 1,
            more: &property("Footprint", "L:R_1"),
        })
    };
    vec![
        r("R1", 50.8),
        r("R2", 60.96),
        label("label", "A", (48.26, 50.8)),
        label("label", "B", (53.34, 50.8)),
        label("label", "A", (48.26, 60.96)),
        label("label", "B", (53.34, 60.96)),
    ]
}

#[test]
fn renumbered_parts_with_new_values_and_footprints_go_back_as_one_step() {
    let folder = Folder::new("back-renumbered");
    // The board swapped the numbers of R1 and R2, and gave R2 another value and footprint.
    let board = [
        footprint("L:R_1", "R2", "R", "R1-1", &["/A", "/B"]),
        footprint("L:R_2", "R1", "10k", "R2-1", &["/A", "/B"]),
    ];
    let project = open(&folder, &resistors(), &board);
    let board = &project.board.board;
    let all = proposals(&project.schematic, board);
    let kinds: Vec<(Kind, &str, &str)> = all.iter().map(|p| (p.kind, &*p.subject, &*p.note)).collect();
    assert_eq!(
        kinds,
        [
            (Kind::Replace, "R2", "to R_2"),
            (Kind::Rename, "R1", "to R2"),
            (Kind::Rename, "R2", "to R1"),
            (Kind::Value, "R2", "R to 10k"),
        ]
    );
    let mut history = History::new(project.schematic.clone());
    // All but the value.
    assert_eq!(carry_out(&mut history, board, |p| p.kind != Kind::Value), 3);
    let now = history.schematic().clone();
    assert_eq!(reference_of(&now, "R1-1"), "R2");
    assert_eq!(reference_of(&now, "R2-1"), "R1");
    assert_eq!(field(&now, "R2-1", "Footprint"), "L:R_2");
    assert_eq!(field(&now, "R2-1", "Value"), "R");
    let left = proposals(&now, board);
    assert_eq!(left.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Value]);
    // One step takes it all back.
    assert_eq!(history.depth(), 1);
    history.undo().unwrap();
    assert_eq!(reference_of(history.schematic(), "R1-1"), "R1");
    assert_eq!(field(history.schematic(), "R2-1", "Footprint"), "L:R_1");
}

#[test]
fn swapped_units_swap_back_and_swapped_pins_say_what_to_do() {
    let folder = Folder::new("back-swapped");
    let unit = |unit, y| {
        symbol(&Placed {
            id: "TWO",
            reference: "U1",
            at: (100.0, y),
            unit,
            more: "",
        })
    };
    let mut sheet = resistors();
    sheet.extend([
        unit(1, 100.0),
        unit(2, 120.0),
        label("label", "X", (100.0, 100.0)),
        label("label", "Y", (100.0, 120.0)),
    ]);
    let board = [
        // The board has R1's pins and U1's units the other way round.
        footprint("L:R_1", "R1", "R", "R1-1", &["/B", "/A"]),
        footprint("L:R_1", "R2", "R", "R2-1", &["/A", "/B"]),
        footprint("L:TWO", "U1", "TWO", "U1-1", &["/Y", "/X"]),
    ];
    let project = open(&folder, &sheet, &board);
    let board = &project.board.board;
    let all = proposals(&project.schematic, board);
    let said: Vec<(Kind, &str, Option<&str>)> = all
        .iter()
        .map(|p| (p.kind, &*p.subject, p.obstacle.as_deref()))
        .collect();
    assert!(said.contains(&(Kind::SwapUnits, "U1", None)), "{said:#?}");
    let pins = (
        Kind::SwapPins,
        "R1 pins 1 and 2",
        Some("Swap the wires of pins 1 and 2 by hand."),
    );
    assert!(said.contains(&pins), "{said:#?}");
    let mut history = History::new(project.schematic.clone());
    assert_eq!(carry_out(&mut history, board, |p| p.kind == Kind::SwapUnits), 1);
    let unit_of = |uuid: &str| {
        let symbols = &history.schematic().sheets[0].symbols;
        symbols.iter().find(|s| &*s.uuid == uuid).unwrap().instances[0].unit
    };
    assert_eq!((unit_of("U1-1"), unit_of("U1-2")), (2, 1));
    let left = proposals(history.schematic(), board);
    assert!(left.iter().all(|p| p.kind != Kind::SwapUnits), "{left:#?}");
}

#[test]
fn a_net_with_only_another_made_up_name_is_left_out_but_a_labelled_one_is_not() {
    let folder = Folder::new("back-renamed-net");
    // The board calls net A otherwise, and R2's first pad is on a net of its own where the schematic joins it to A.
    let board = [
        footprint("L:R_1", "R1", "R", "R1-1", &["/OLD", "/B"]),
        footprint("L:R_1", "R2", "R", "R2-1", &["/OLD", "/B"]),
    ];
    let project = open(&folder, &resistors(), &board);
    let all = proposals(&project.schematic, &project.board.board);
    let subjects: Vec<&str> = all.iter().map(|p| &*p.subject).collect();
    assert_eq!(subjects, ["R1 pin 1", "R2 pin 1"], "{all:#?}");
    // R1 and R2 joined pin to pin, on a net without a label, whose made-up name differs on the board.
    let r = |reference, x| {
        symbol(&Placed {
            id: "R",
            reference,
            at: (x, 50.8),
            unit: 1,
            more: &property("Footprint", "L:R_1"),
        })
    };
    let sheet = [
        r("R1", 50.8),
        r("R2", 55.88),
        label("label", "A", (48.26, 50.8)),
        label("label", "B", (58.42, 50.8)),
    ];
    let board = [
        // A board may have a net that no pad is on, which is no reason to think the name is taken.
        "(segment (start 0 0) (end 1 0) (width 0.2) (layer \"F.Cu\") (net \"Net-(R1-Pad2)\") (uuid \"t\"))".to_owned(),
        footprint("L:R_1", "R1", "R", "R1-1", &["/A", "Net-(R2-Pad1)"]),
        footprint("L:R_1", "R2", "R", "R2-1", &["Net-(R2-Pad1)", "/B"]),
    ];
    let folder = Folder::new("back-renamed-net-2");
    let project = open(&folder, &sheet, &board);
    let differences = compare(&project.schematic, &project.nets, &project.board.board, Match::Links);
    assert_eq!(differences.len(), 2, "{differences:#?}");
    let net = |d: &ecad_check::parity::Difference| match &d.change {
        ecad_check::parity::Change::MoveToNet { net, .. } => net.clone(),
        _ => None,
    };
    assert_eq!(net(&differences[0]).as_deref(), Some("Net-(R1-Pad2)"));
    assert_eq!(proposals(&project.schematic, &project.board.board), []);
}
