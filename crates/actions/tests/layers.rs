//! Other copper layers in a draft, and what the actions after it do with them. Those that ask KiCad run with
//! `cargo test --release -p ecad-actions --test layers -- --ignored --nocapture`.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
mod common;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

use common::{of, take};
use ecad_actions::Watch;
use ecad_actions::{BoardFile, Draft, Size, Start};
use ecad_kicad::{load_board, write_board};
use ecad_model::*;
use ecad_needs::Corrections;
use kicad_trial::{Trial, faults, new_faults, resaved_by_kicad};
use serde_json::json;

/// A file with two parts of four pads each, whose nets A to C cross and whose fourth is ground, and no stackup.
struct Small(PathBuf);

impl Small {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-layers-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let part = |name: &str, x: f64, nets: [&str; 4]| {
            let pads = nets.iter().enumerate().map(|(n, net)| {
                let y = n as f64 * 2. - 3.;
                format!(
                    r#"(pad "{}" smd rect (at 0 {y}) (size 1 0.8) (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}")
                        (uuid "{name}{n}"))"#,
                    n + 1
                )
            });
            format!(
                r#"(footprint "Small:{name}" (layer "F.Cu") (uuid "{name}") (at {x} 10) (attr smd)
                    (property "Reference" "{name}" (at 0 -5 0) (layer "F.Fab") (uuid "{name}r")
                        (effects (font (size 1 1) (thickness 0.15)))) {})"#,
                pads.collect::<String>()
            )
        };
        let text = format!(
            r#"(kicad_pcb (version 20260206) (generator "pcbnew") (general (thickness 1.6))
                (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user)
                    (15 "B.Paste" user) (5 "F.SilkS" user) (7 "B.SilkS" user) (35 "F.Fab" user) (25 "Edge.Cuts" user))
                (gr_rect (start 0 0) (end 30 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")
                    (uuid "edge")) {}{})"#,
            part("U1", 8., ["A", "B", "C", "GND"]),
            part("U2", 22., ["C", "B", "A", "GND"])
        );
        let small = Self(folder);
        fs::write(small.path(), text).unwrap();
        small
    }

    fn path(&self) -> PathBuf {
        self.0.join("small.kicad_pcb")
    }

    fn start(&self) -> Start {
        start_of(&self.path())
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn start_of(path: &std::path::Path) -> Start {
    let loaded = load_board(path).unwrap();
    Start {
        board: loaded.board.clone(),
        settings: ecad_kicad::load_settings(path, &loaded).unwrap(),
        file: Some(BoardFile {
            path: path.to_owned(),
            loaded: Arc::new(loaded),
        }),
        ..Start::default()
    }
}

/// Four layers with ground on the second, and everything routed.
fn laid_out(start: Start) -> Draft {
    let mut draft = Draft::new(start).unwrap();
    take(&mut draft, "set_layers", json!({ "copper_layers": 4 })).unwrap();
    take(
        &mut draft,
        "add_area",
        json!({ "net": "GND", "layers": ["In1.Cu", "B.Cu"] }),
    )
    .unwrap();
    take(&mut draft, "fan_out", json!({ "part": "U1", "pads": ["4"] })).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();
    take(&mut draft, "stitch", json!({ "net": "GND", "pitch_mm": 5 })).unwrap();
    draft
}

fn copper(board: &Board) -> Vec<String> {
    board
        .copper()
        .map(|layer| board.layers[usize::from(layer.0)].name.to_string())
        .collect()
}

#[test]
fn the_actions_after_it_use_the_new_layers() {
    let small = Small::new("after");
    let draft = laid_out(small.start());
    let board = draft.board();
    assert_eq!(copper(board), ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]);
    assert_eq!(Size::of(board).open, 0);
    let filled = |layer: u8| board.zones[0].fills.iter().any(|fill| fill.layer == LayerId(layer));
    assert!(filled(1) && filled(3), "the plane is on the inner layer");
    assert!(
        board.tracks.iter().all(|track| track.layer != LayerId(1)),
        "no track cuts the plane"
    );
    assert!(board.vias.iter().all(|via| via.span == (LayerId(0), LayerId(3))));
    assert!(board.vias.len() > 6);

    // It is the file of this board that it is written to.
    let layered = draft.layered().unwrap();
    let names = [("F.Cu", "F.Cu"), ("B.Cu", "B.Cu")].map(|(was, is)| (was.to_owned(), is.to_owned()));
    assert_eq!(layered.names, BTreeMap::from(names));
    fs::write(
        small.path(),
        write_board(&layered.file.loaded, board).unwrap().to_bytes(),
    )
    .unwrap();
    let again = load_board(&small.path()).unwrap().board;
    assert_eq!((&again.layers, &again.stackup), (&board.layers, &board.stackup));
    assert_eq!(
        (again.tracks.len(), again.vias.len()),
        (board.tracks.len(), board.vias.len())
    );
}

#[test]
fn it_is_taken_back_and_taken_again() {
    let small = Small::new("back");
    let mut draft = laid_out(small.start());
    let again = draft.again(small.start(), Watch::default()).unwrap();
    assert_eq!(Size::of(again.board()), Size::of(draft.board()));
    while draft.steps().len() > 1 {
        draft.undo().unwrap();
    }
    assert!(draft.layered().is_some());
    assert_eq!(draft.undo().unwrap().kind.name, "set_layers");
    assert!(draft.layered().is_none());
    assert_eq!((copper(draft.board()).len(), draft.board().stackup.len()), (2, 0));
    let needs = json!([{ "ask": "edge", "of": ["U1"], "why": "The case.", "source": "user" }]);
    take(&mut draft, "set_layout_needs", json!({ "needs": needs })).unwrap();
    // Six layers by way of four are six.
    for count in [4, 6] {
        take(&mut draft, "set_layers", json!({ "copper_layers": count })).unwrap();
    }
    assert_eq!(copper(draft.board()).len(), 6);
    assert_eq!(
        Corrections::on(draft.board()).needs.len(),
        1,
        "no file of KiCad has them"
    );
}

#[test]
fn accepted_findings_are_still_about_the_same_things() {
    let small = Small::new("accepted");
    let project = json!({ "board": { "design_settings": {
        "drc_exclusions": [["clearance|1000|2000|U11|U21", "As agreed"]],
        "rule_severities": { "clearance": "warning" }
    } } });
    let path = small.path().with_extension("kicad_pro");
    fs::write(&path, project.to_string()).unwrap();
    let mut start = small.start();
    let loaded = start.file.as_ref().unwrap().loaded.clone();
    start.board.check_settings = Some(Arc::new(loaded.check_settings_in(&path)));
    let mut draft = Draft::new(start).unwrap();
    // The first four layers move everything along in the file, and the next six do so again.
    for count in [0, 4, 6] {
        if count > 0 {
            take(&mut draft, "set_layers", json!({ "copper_layers": count })).unwrap();
        }
        let board = draft.board();
        let settings = board.check_settings.as_ref().expect("the project's settings");
        let pads = |part: usize| (board.footprints[part].src, board.footprints[part].pads[1].src);
        let items = &settings.exclusions[0].items;
        let found: Vec<_> = items.iter().map(|item| (item.part, item.src)).collect();
        assert_eq!(found, [pads(0), pads(1)], "{count} layers");
        assert_eq!(settings.exclusions[0].comment.as_ref(), "As agreed");
        assert_eq!(settings.severities.len(), 1);
    }
}

#[test]
fn a_stackup_is_chosen_by_what_is_asked() {
    let small = Small::new("asked");
    let mut draft = Draft::new(small.start()).unwrap();
    let mut set = |given| take(&mut draft, "set_layers", given).map(|done| done.said + &done.left.join(""));
    let said = set(json!({ "copper_layers": 4 })).unwrap();
    assert!(
        said.starts_with(
            "4 copper layers, 1.6 mm thick. Stackup JLC04161H-7628 from JLCPCB: 0.21 mm from outer to next layer"
        ),
        "{said}"
    );
    assert!(
        said.contains("Planes: In1.Cu, In2.Cu.") && said.contains("JLC04161H-3313"),
        "{said}"
    );
    let same = set(json!({ "copper_layers": 4 })).unwrap_err();
    assert_eq!(same, "The board has the stackup JLC04161H-7628 already.");
    let said = set(json!({ "copper_layers": 4, "stackup": "jlc04161h-3313", "inner": ["plane", "signal"] })).unwrap();
    assert!(said.contains("Plane: In1.Cu."), "{said}");
    let said = set(json!({ "copper_layers": 4, "inner_copper_um": 35 })).unwrap();
    assert!(said.contains("35 µm inside"), "{said}");

    let mut refused = |given| set(given).unwrap_err();
    assert_eq!(
        refused(json!({ "copper_layers": 5 })),
        "Standard stackups have 2, 4, 6 or 8 copper layers. Others are made in Board setup."
    );
    assert!(refused(json!({ "copper_layers": 4, "thickness_mm": 3.2 })).contains("is about 3.2 mm thick"));
    assert!(refused(json!({ "copper_layers": 4, "stackup": "X" })).contains("is called X. There are: JLC04161H-7628"));
    assert!(refused(json!({ "copper_layers": 4, "inner": ["plane"] })).contains("2 here"));
    assert!(refused(json!({ "copper_layers": 4, "inner": ["plane", "ground"] })).contains("and not ground"));

    let mut no_file = Draft::new(of(common::board())).unwrap();
    let why = take(&mut no_file, "set_layers", json!({ "copper_layers": 6 })).unwrap_err();
    assert_eq!(why, "The layers of a board without a file can't be changed.");
    assert_eq!((copper(no_file.board()).len(), no_file.steps().len()), (4, 0));
}

#[test]
fn what_is_on_a_layer_that_would_go_is_named() {
    let small = Small::new("on");
    let mut draft = laid_out(small.start());
    let why = take(&mut draft, "set_layers", json!({ "copper_layers": 2 })).unwrap_err();
    assert!(why.starts_with("In1.Cu, In2.Cu would go, with "), "{why}");
    assert!(why.contains("1 area"), "{why}");
}

/// Saves the board of a draft beside the project's settings, where KiCad finds them.
fn saved(draft: &Draft, trial: &Trial) -> PathBuf {
    let path = trial.folder.join("after.kicad_pcb");
    let file = &draft.layered().unwrap().file;
    fs::write(&path, write_board(&file.loaded, draft.board()).unwrap().to_bytes()).unwrap();
    for other in ["kicad_pro", "kicad_dru"] {
        let from = trial.path.with_extension(other);
        if from.exists() {
            fs::copy(from, path.with_extension(other)).unwrap();
        }
    }
    path
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_finds_nothing_wrong_with_what_is_laid_out_on_it() {
    let small = Small::new("kicad");
    let draft = laid_out(small.start());
    let trial = Trial::read(&small.path());
    let path = saved(&draft, &trial);
    let found = faults(&path);
    println!("{found:?}");
    // The parts are from no library.
    let real = found.keys().filter(|kind| !kind.starts_with("lib_footprint"));
    assert_eq!(real.count(), 0, "{found:?}");
    let read = resaved_by_kicad(&path);
    // KiCad lists the other layers in an order of its own.
    assert_eq!(read.stackup, draft.board().stackup);
    assert_eq!(read.layers[..4], draft.board().layers[..4]);
}

/// Two-layer boards with parts, tracks and areas.
const BOARDS: [&str; 4] = [
    "demos/pic_programmer/pic_programmer.kicad_pcb",
    "demos/interf_u/interf_u.kicad_pcb",
    "demos/complex_hierarchy/complex_hierarchy.kicad_pcb",
    "qa/data/pcbnew/issue6039.kicad_pcb",
];

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_finds_nothing_new_on_boards_with_tracks() {
    for path in BOARDS {
        let path = boards::corpus().join("kicad").join(path);
        let trial = Trial::read(&path);
        let mut draft = Draft::new(start_of(&path)).unwrap();
        let count = if draft.board().copper().count() == 2 { 4 } else { 6 };
        let done = take(&mut draft, "set_layers", json!({ "copper_layers": count })).unwrap();
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let after = saved(&draft, &trial);
        let more = new_faults(&before, &faults(&after));
        println!("{}: {} {more:?}", path.display(), done.said);
        assert!(more.is_empty(), "{}: {more:?}", path.display());
        assert_eq!(resaved_by_kicad(&after).stackup, draft.board().stackup);
    }
}

#[test]
fn the_limits_come_from_the_maker_of_the_stackup_or_the_one_named() {
    let small = Small::new("limits");
    let mut draft = Draft::new(small.start()).unwrap();
    let mut set = |given| {
        let done = take(&mut draft, "set_layers", given).unwrap();
        let whose = ecad_edit::MakerLimits::on(draft.board()).map(|(maker, _)| maker.name);
        (done.said, whose)
    };
    let (_, whose) = set(json!({ "copper_layers": 2 }));
    assert_eq!(whose, None, "nobody has been chosen");
    assert_eq!(set(json!({ "copper_layers": 4 })).1, Some("JLCPCB"));
    let (said, whose) = set(json!({ "copper_layers": 4, "maker": "Multi-CB", "thickness_mm": 1.55 }));
    assert!(
        said.contains("from Multi-CB") && said.contains("Limits of Multi-CB"),
        "{said}"
    );
    assert_eq!(whose, Some("Multi-CB"));
    let (said, whose) = set(json!({ "copper_layers": 2, "maker": "AISLER ENIG" }));
    assert!(said.contains("Copper 35 µm. Limits of AISLER ENIG"), "{said}");
    assert_eq!(whose, Some("AISLER ENIG"));

    // What the user has set stays, unless a maker is named.
    let mut start = small.start();
    Arc::make_mut(&mut start.board.limits).hole = Some(mm(0.4));
    let mut draft = Draft::new(start).unwrap();
    take(&mut draft, "set_layers", json!({ "copper_layers": 4 })).unwrap();
    assert_eq!(draft.board().limits.hole, Some(mm(0.4)));
}

#[test]
fn a_width_by_impedance_counts_the_ground_that_is_poured_later() {
    let small = Small::new("beside");
    let mut draft = Draft::new(small.start()).unwrap();
    take(&mut draft, "set_layers", json!({ "copper_layers": 4 })).unwrap();
    let class = json!({ "class": "Clock", "track_ohm": 50 });
    let before = take(&mut draft, "set_net_class", class.clone()).unwrap().said;
    assert!(
        before.contains("counts ground beside it on F.Cu, 0.2 mm away"),
        "{before}"
    );
    let width = |draft: &Draft| draft.board().net_settings.class("Clock").unwrap().values.track_width;
    let laid = width(&draft);
    let area = json!({ "net": "GND", "layers": ["F.Cu"], "corners_mm": [[0, 0], [9, 0], [9, 9]] });
    take(&mut draft, "add_area", area).unwrap();
    let after = take(&mut draft, "set_net_class", class).unwrap().said;
    assert!(!after.contains("beside"), "{after}");
    assert_eq!(width(&draft), laid, "the ground doesn't change what was laid before it");
}
