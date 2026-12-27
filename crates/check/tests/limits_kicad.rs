//! The limits of the board, written by us: that KiCad judges the board by them, and that we do so in the same way.
//!
//! Run it with `cargo test --release -p ecad-check --test limits_kicad -- --ignored --nocapture`.

mod boards;
mod net_trial;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use boards::corpus;
use boards::names::Key;
use ecad_edit::MakerLimits;
use ecad_kicad::{ProjectRules, load_board};
use ecad_model::{Limit, Limits, mm};
use net_trial::Trial;

const EDGE: &str = "copper_edge_clearance";

/// The kinds that the limits decide.
const KINDS: [&str; 9] = [
    "clearance",
    "track_width",
    "via_diameter",
    "annular_width",
    "drill_out_of_range",
    "hole_to_hole",
    "hole_clearance",
    EDGE,
    "padstack",
];

/// Things that lie between the limits of the board makers and KiCad's own, one for each limit.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user)) (net 0 "") (net 1 "A") (net 2 "B")
(gr_rect (start 0 0) (end 30 30) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "00000000-0000-0000-0000-000000000001"))
(segment (start 5 5) (end 9 5) (width 0.25) (layer "F.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000002"))
(segment (start 5 5.38) (end 9 5.38) (width 0.25) (layer "F.Cu") (net 2) (uuid "00000000-0000-0000-0000-000000000003"))
(segment (start 5 8) (end 9 8) (width 0.12) (layer "F.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000004"))
(segment (start 0.375 12) (end 0.375 16) (width 0.25) (layer "F.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000005"))
(via (at 12 12) (size 0.45) (drill 0.2) (layers "F.Cu" "B.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000006"))
(via (at 12.41 12) (size 0.45) (drill 0.2) (layers "F.Cu" "B.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000007"))
(via (at 16 12) (size 0.46) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000008"))
(footprint "H" (layer "F.Cu") (at 20 20) (uuid "00000000-0000-0000-0000-000000000009")
  (pad "" np_thru_hole circle (at 0 0) (size 1 1) (drill 1) (layers "*.Cu") (uuid "00000000-0000-0000-0000-000000000010")))
(segment (start 18 20.835) (end 22 20.835) (width 0.25) (layer "F.Cu") (net 1) (uuid "00000000-0000-0000-0000-000000000011"))
)"#;

const PROJECT: &str = r#"{
  "board": { "design_settings": { "rules": { "min_copper_edge_clearance": 0.5 } } },
  "net_settings": { "meta": { "version": 4 }, "classes": [ {
    "bus_width": 12, "clearance": 0.1, "diff_pair_gap": 0.25, "diff_pair_via_gap": 0.25, "diff_pair_width": 0.2,
    "line_style": 0, "microvia_diameter": 0.3, "microvia_drill": 0.1, "name": "Default",
    "pcb_color": "rgba(0, 0, 0, 0.000)", "priority": 2147483647, "schematic_color": "rgba(0, 0, 0, 0.000)",
    "track_width": 0.2, "via_diameter": 0.6, "via_drill": 0.3, "wire_width": 6
  } ] }
}"#;

/// What KiCad finds of those kinds under these limits, once we find the same.
fn found(folder: &std::path::Path, limits: &Limits, what: &str) -> BTreeSet<Key> {
    let path = folder.join("board.kicad_pcb");
    let project = path.with_extension("kicad_pro");
    let before = ProjectRules::read(&project);
    let mut after = before.clone();
    after.limits = Arc::new(before.limits.with(limits));
    after.write(&project, &before).unwrap();
    let trial = Trial::new(&path);
    let routing = trial.loaded.board.net_routing.clone();
    let [theirs, ours] = trial.found(None, &routing).map(|all| -> BTreeSet<Key> {
        all.into_iter()
            .filter(|(kind, _)| KINDS.contains(&kind.as_str()))
            .collect()
    });
    println!("{what}: KiCad {}, ours {}", theirs.len(), ours.len());
    // Near a corner of the outline either of its two lines can be named.
    let near_edges = |all: &BTreeSet<Key>| all.iter().filter(|(kind, _)| kind == EDGE).count();
    assert_eq!(near_edges(&theirs), near_edges(&ours), "{what}");
    let only = |one: &BTreeSet<Key>, other: &BTreeSet<Key>| {
        one.difference(other)
            .filter(|(kind, _)| kind != EDGE)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!((only(&theirs, &ours), only(&ours, &theirs)), (vec![], vec![]), "{what}");
    theirs
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-limits-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_judges_a_board_by_the_limits_we_write() {
    let folder = folder("small");
    let path = folder.join("board.kicad_pcb");
    std::fs::write(&path, BOARD).unwrap();
    std::fs::write(path.with_extension("kicad_pro"), PROJECT).unwrap();
    let kinds = |found: &BTreeSet<Key>| found.iter().map(|(kind, _)| kind.clone()).collect::<BTreeSet<_>>();

    let usual = found(&folder, &Limits::default(), "KiCad's own limits");
    println!("{:?}", kinds(&usual));
    let board = load_board(&path).unwrap().board;
    for maker in MakerLimits::for_board(&board) {
        found(&folder, &maker.limits(), maker.name);
    }
    let jlcpcb = found(&folder, &MakerLimits::for_board(&board)[0].limits(), "JLCPCB");
    assert_eq!(jlcpcb, BTreeSet::new(), "all of it can be built there");

    // One by one, each a little more than what is there.
    let none = MakerLimits::for_board(&board)[0].limits();
    for (limit, length, kind) in [
        (Limit::Clearance, 0.14, "clearance"),
        (Limit::TrackWidth, 0.13, "track_width"),
        (Limit::ViaSize, 0.455, "via_diameter"),
        (Limit::AnnularRing, 0.081, "annular_width"),
        (Limit::Hole, 0.21, "drill_out_of_range"),
        (Limit::HoleToHole, 0.215, "hole_to_hole"),
        (Limit::HoleToCopper, 0.215, "hole_clearance"),
        (Limit::CopperToEdge, 0.26, EDGE),
    ] {
        let mut limits = none.clone();
        limit.set(&mut limits, Some(mm(length)));
        let found = found(&folder, &limits, limit.title());
        assert_eq!(kinds(&found), [kind.to_owned()].into(), "{limit:?}");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// A real board, with the limits of each maker in turn.
#[test]
#[ignore = "needs the KiCad corpus and kicad-cli"]
fn a_real_board_is_judged_alike_by_the_limits_of_each_maker() {
    let from = corpus().join("kicad/demos/royalblue54L_feather/RoyalBlue54L-Feather");
    let folder = folder("real");
    let path = folder.join("board.kicad_pcb");
    for ending in ["kicad_pcb", "kicad_pro"] {
        std::fs::copy(from.with_extension(ending), path.with_extension(ending)).unwrap();
    }
    let board = load_board(&path).unwrap().board;
    for maker in MakerLimits::for_board(&board) {
        found(&folder, &maker.limits(), maker.name);
    }
    let _ = std::fs::remove_dir_all(&folder);
}
