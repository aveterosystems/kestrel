//! Updates small enough to work out by hand.

use ecad_edit::{Command, History, Item};
use ecad_kicad::KicadFolders;
use ecad_model::*;
use ecad_update::{Kind, Proposal, plan};

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod project;
#[path = "../../check/tests/small/mod.rs"]
mod small;
use common::Folder;
use project::Project;
use small::{Placed, label, property, symbol, wire};

const FOOTPRINT: &str = r#"(footprint "R_1" (version 20260206) (generator "pcbnew") (layer "F.Cu")
  (property "Reference" "REF**" (at 0 -1 0) (layer "F.SilkS") (uuid "1") (effects (font (size 1 1))))
  (property "Value" "R_1" (at 0 1 0) (layer "F.Fab") (uuid "2") (effects (font (size 1 1)))) (attr smd)
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "3"))
  (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "4"))
  (pad "2" smd rect (at 3 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "5"))
  (pad "" np_thru_hole circle (at 0 3) (size 1 1) (drill 1) (layers "*.Cu" "*.Mask") (uuid "6")))"#;

/// R1 from A to B and R2 from B to nothing, with a board that starts out as `items`.
fn project(folder: &Folder, items: &str, more: &[String]) -> Project {
    let library = folder.0.join("own.pretty");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("R_1.kicad_mod"), FOOTPRINT).unwrap();
    let table = r#"(fp_lib_table (lib (name "L")(type "KiCad")(uri "${KIPRJMOD}/own.pretty")))"#;
    std::fs::write(folder.0.join("fp-lib-table"), table).unwrap();
    let r = |reference, y| {
        symbol(&Placed {
            id: "R",
            reference,
            at: (50.8, y),
            unit: 1,
            more: &property("Footprint", "L:R_1"),
        })
    };
    let sheet = [
        r("R1", 50.8),
        r("R2", 60.96),
        label("label", "A", (45.72, 50.8)),
        label("label", "B", (55.88, 50.8)),
        label("label", "B", (45.72, 60.96)),
        wire((45.72, 50.8), (48.26, 50.8)),
        wire((53.34, 50.8), (55.88, 50.8)),
        wire((45.72, 60.96), (48.26, 60.96)),
        "(no_connect (at 53.34 60.96) (uuid \"n\"))".to_owned(),
    ];
    small::schematic_in(folder, &[&sheet, more].concat());
    let layers = "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (1 \"F.Mask\" user) (5 \"F.SilkS\" user) \
                  (35 \"F.Fab\" user) (25 \"Edge.Cuts\" user))";
    let layers = if items.is_empty() { "" } else { layers };
    let board = format!("(kicad_pcb (version 20260206) (generator \"pcbnew\") {layers} {items})");
    std::fs::write(folder.0.join("t.kicad_pcb"), board).unwrap();
    let none = folder.0.join("none");
    let folders = KicadFolders {
        settings: none.clone(),
        shared: none,
    };
    Project::open(&folder.0.join("t.kicad_pcb"), folders)
}

fn nets<'a>(board: &'a Board, reference: &str) -> Vec<&'a str> {
    let part = board.footprints.iter().find(|f| f.reference() == reference).unwrap();
    part.pads.iter().map(|p| &*board.nets[p.net.0 as usize].name).collect()
}

#[test]
fn an_empty_board_gets_every_part_beside_each_other_on_its_nets() {
    let folder = Folder::new("empty");
    let mut project = project(&folder, "", &[]);
    let mut h = History::new(project.board.board.clone());
    assert_eq!(project.update(&mut h), 2);
    let board = h.board().clone();
    assert_eq!(nets(&board, "R1"), ["/A", "/B", "/B", ""]);
    // Two pads of a pin that joins nothing must not ask for a track between them.
    let loose = "unconnected-(R2-Pad2)";
    assert_eq!(nets(&board, "R2"), ["/B", loose, &format!("{loose}_1"), ""]);
    assert_eq!(project.differences(&board), []);
    let [a, b] = [0, 1].map(|n| ecad_edit::body(&board, Item::Footprint(n)));
    assert!(a.max.x < b.min.x || b.max.x < a.min.x || a.max.y < b.min.y || b.max.y < a.min.y);
    // And so it is after saving and opening it again.
    project.save(&board);
    assert_eq!(project.differences(&project.board.board), []);
    h.undo().unwrap();
    // The one net left is the one that stands for none.
    assert!(h.board().footprints.is_empty() && h.board().nets.len() == 1);
}

/// R1 and R2 as the schematic has them but for their nets, with tracks from R1.
fn placed(nets: [&str; 4]) -> String {
    let part = |reference: &str, x: i32, nets: &[&str]| {
        let pad = |number: &str, x: i32, net: &str| {
            format!(
                "(pad \"{number}\" smd rect (at {x} 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net \"{net}\") \
                 (uuid \"p\"))"
            )
        };
        format!(
            "(footprint \"L:R_1\" (layer \"F.Cu\") (uuid \"f{reference}\") (at {x} 10) (path \"/{reference}-1\")
              (property \"Reference\" \"{reference}\" (at 0 0 0) (layer \"F.SilkS\"))
              (property \"Value\" \"R\" (at 0 0 0) (layer \"F.Fab\")) {} {})",
            pad("1", -1, nets[0]),
            pad("2", 1, nets[1])
        )
    };
    let track = |from: (i32, i32), to: (i32, i32), net: &str| {
        format!(
            "(segment (start {} {}) (end {} {}) (width 0.2) (layer \"F.Cu\") (net \"{net}\") (uuid \"t\"))",
            from.0, from.1, to.0, to.1
        )
    };
    [
        part("R1", 10, &nets[..2]),
        part("R2", 20, &nets[2..]),
        track((9, 10), (9, 5), nets[0]),
        track((11, 10), (15, 10), nets[1]),
        track((30, 30), (31, 30), nets[1]),
    ]
    .concat()
}

fn accept(project: &mut Project, h: &mut History, wanted: impl Fn(&Proposal) -> bool) {
    let (all, footprints) = project.proposals(h.board());
    let accepted: Vec<_> = all.into_iter().filter(wanted).map(|p| p.difference).collect();
    let to = plan(h.board(), &accepted, &footprints, &mut |_| NetClass::default());
    h.apply(&Command::Update(to.into())).unwrap();
}

fn track_nets(board: &Board) -> Vec<&str> {
    board
        .tracks
        .iter()
        .map(|t| &*board.nets[t.net.0 as usize].name)
        .collect()
}

const LOOSE: &str = "unconnected-(R2-Pad2)";

#[test]
fn tracks_follow_a_net_with_a_new_name() {
    let folder = Folder::new("renamed");
    let mut project = project(&folder, &placed(["/A", "/OLD", "/OLD", LOOSE]), &[]);
    let mut h = History::new(project.board.board.clone());
    accept(&mut project, &mut h, |_| true);
    assert_eq!(project.differences(h.board()), []);
    // Even the one that leads nowhere, as the whole net has another name.
    assert_eq!(track_nets(h.board()), ["/A", "/B", "/B"]);
}

#[test]
fn settings_follow_a_net_with_a_new_name() {
    let folder = Folder::new("renamed_settings");
    let mut project = project(&folder, &placed(["/A", "/OLD", "/OLD", LOOSE]), &[]);
    let rule = |net: &str| {
        format!(
            "(version 1)\n(rule own\n\t(condition \"A.NetName == '{net}'\")\n\t(constraint track_width (min 0.3mm)))\n"
        )
    };
    let mut board = project.board.board.clone();
    board.custom_rules = Some(rule("/OLD").into());
    let first = NetRouting {
        priority: 9,
        ..NetRouting::default()
    };
    std::sync::Arc::make_mut(&mut board.net_routing).insert("/OLD".into(), first.clone());
    let mut h = History::new(board);
    accept(&mut project, &mut h, |_| true);
    assert_eq!(h.board().custom_rules.as_deref(), Some(&*rule("/B")));
    assert_eq!(h.board().net_routing.get("/B"), Some(&first));
    assert_eq!(h.board().net_routing.len(), 1);
    h.undo();
    assert_eq!(h.board().custom_rules.as_deref(), Some(&*rule("/OLD")));
}

#[test]
fn only_tracks_of_the_pads_that_leave_go_with_them() {
    let folder = Folder::new("split");
    // R1's second pad was on R2's net and its first on a net of its own that is right.
    let via = |more: &str| {
        format!("(via (at 15 10) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") {more} (net \"/A\") (uuid \"v\"))")
    };
    let items = placed(["/B", "/A", "/A", LOOSE]) + &via("") + &via("(free yes)");
    let mut project = project(&folder, &items, &[]);
    let mut h = History::new(project.board.board.clone());
    // Everything but R2: its first pad stays on A, so the net as a whole has not moved.
    accept(&mut project, &mut h, |p| !p.subject.starts_with("R2"));
    assert_eq!(nets(h.board(), "R1"), ["/A", "/B"]);
    assert_eq!(nets(h.board(), "R2")[0], "/A");
    assert_eq!(track_nets(h.board()), ["/A", "/B", "/A"]);
    // A via at the end of the track goes along, but not one that is free.
    let via_nets: Vec<_> = h.board().vias.iter().map(|v| v.net).collect();
    assert_eq!(via_nets, ["/B", "/A"].map(|name| h.board().net(name).unwrap()));
}

#[test]
fn what_cannot_be_done_says_why() {
    let folder = Folder::new("obstacles");
    let other = |reference: &str, footprint: &str, y: f64| {
        symbol(&Placed {
            id: "R",
            reference,
            at: (100.0, y),
            unit: 1,
            more: &property("Footprint", footprint),
        })
    };
    let more = [
        other("R3", "", 100.0),
        other("R4", "L:Gone", 110.0),
        other("R5", "No:R", 120.0),
    ];
    let items =
        placed(["/A", "/B", "/B", LOOSE]).replacen("(footprint \"L:R_1\"", "(footprint \"L:X\" (locked yes)", 1);
    let items = items.replacen("(property \"Reference\" \"R2\"", "(property \"Reference\" \"R9\"", 1);
    let items = items.replacen("(path \"/R2-1\")", "(locked yes)", 1);
    let mut project = project(&folder, &items, &more);
    let board = project.board.board.clone();
    let (all, _) = project.proposals(&board);
    let why = |kind, subject: &str| {
        let found = all.iter().find(|p| p.kind == kind && p.subject == subject);
        found
            .unwrap_or_else(|| panic!("{subject} {all:#?}"))
            .obstacle
            .as_deref()
    };
    assert_eq!(why(Kind::Add, "R2"), None);
    assert_eq!(why(Kind::Add, "R3"), Some("No footprint set in the schematic."));
    assert_eq!(
        why(Kind::Add, "R4"),
        Some("Footprint not found: the library L has no Gone.")
    );
    assert_eq!(
        why(Kind::Add, "R5"),
        Some("Footprint not found: library No isn't in any library table.")
    );
    assert_eq!(
        why(Kind::Replace, "R1"),
        Some("R1 is locked. Unlock it to change its footprint.")
    );
    assert_eq!(why(Kind::Remove, "R9"), Some("R9 is locked. Unlock it to remove it."));
    let usual: Vec<_> = all.iter().filter(|p| p.is_usual()).map(|p| &*p.subject).collect();
    assert_eq!(usual, ["R2"]);
}

#[test]
fn a_mark_that_only_the_board_has_goes_with_an_update_unless_it_is_refused() {
    let folder = Folder::new("marks");
    let marked = "(path \"/R1-1\") (attr dnp exclude_from_bom exclude_from_pos_files)";
    let items = placed(["/A", "/B", "/B", LOOSE]).replacen("(path \"/R1-1\")", marked, 1);
    let mut project = project(&folder, &items, &[]);
    let mut h = History::new(project.board.board.clone());
    let (all, _) = project.proposals(h.board());
    let said: Vec<_> = all.iter().map(|p| (p.kind, &*p.subject, &*p.note)).collect();
    let line = |note| (Kind::Mark, "R1", note);
    assert_eq!(
        said,
        [
            line("Do not place: off"),
            line("Excluded from BOM: off"),
            line("Excluded from position files: off")
        ]
    );
    assert!(all.iter().all(|p| p.is_usual()));
    accept(&mut project, &mut h, |p| !p.note.starts_with("Do not place"));
    let flags = h.board().footprints[0].flags;
    assert_eq!(
        (flags.do_not_fit, flags.not_in_bom, flags.not_in_positions),
        (true, false, false)
    );
    accept(&mut project, &mut h, |_| true);
    assert_eq!(project.differences(h.board()), []);
}
