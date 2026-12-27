//! Copper layers set in a draft: with the schematic on a new project, and on a board with parts and tracks.

use std::path::PathBuf;

use ecad_assist::Tools;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::{Reader, circuits::empty, reader_of};
use crate::{
    design::open::open_design,
    editing::Then,
    parts::tests::Project,
    workspace::{Workspace, tests::open},
};

fn call(tools: &Reader, name: &str, given: Value) -> String {
    tools.call(name, &given).unwrap_or_else(|why| panic!("{name}: {why}"))
}

/// Puts the draft before the user, who sees it at once.
fn propose(view: &Entity<Workspace>, tools: &Reader, cx: &mut VisualTestContext) {
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |this, _| this.is_trying()));
}

fn show(view: &Entity<Workspace>, cx: &mut VisualTestContext, on: bool) {
    view.update(cx, |this, cx| this.show_proposal(on, cx));
    cx.run_until_parked();
}

fn accept(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
}

/// One step back or forward from the board.
fn step(view: &Entity<Workspace>, cx: &mut VisualTestContext, back: bool) {
    view.update(cx, |this, cx| this.step_both(back, false, cx));
    cx.run_until_parked();
}

fn save(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |this, _| !this.has_changes()), "it was saved");
}

/// Whether there is a board, its copper layers, parts, tracks, areas and symbols. All that is worked out has to be for
/// that board.
fn stand(view: &Entity<Workspace>, cx: &VisualTestContext) -> (bool, [usize; 5]) {
    view.read_with(cx, |this, _| {
        let (design, board) = (&this.design, &this.design.board);
        let copper = board.copper().count();
        assert!(!this.editing.is_relayering() && !this.editing.is_behind() && !this.drafting.is_behind());
        if design.has_board {
            assert_eq!(
                (design.facts.copper.len(), this.board_shows.seen.len()),
                (copper, copper)
            );
            assert_eq!(this.editing.history().board().copper().count(), copper);
        }
        let symbols = design.schematic.sheets.iter().map(|sheet| sheet.symbols.len());
        let counts = [
            if design.has_board { copper } else { 0 },
            board.footprints.len(),
            board.tracks.len(),
            board.zones.len(),
            symbols.sum(),
        ];
        (design.has_board, counts)
    })
}

#[gpui::test]
fn a_new_project_gets_a_circuit_and_four_layers(cx: &mut TestAppContext) {
    let folder = Project::new();
    let file = empty(&folder);
    let (view, cx) = open(open_design(&file).unwrap(), cx);
    view.update(cx, |this, _| {
        this.file = Some(file.clone());
        this.parts.places = folder.places();
    });
    let before = stand(&view, cx);
    let (tools, ..) = reader_of(&view, cx);
    let said = call(&tools, "set_layers", json!({ "copper_layers": 4, "thickness_mm": 1.6 }));
    assert!(
        said.starts_with("4 copper layers, 1.6 mm thick. Stackup JLC04161H-7628 from JLCPCB"),
        "{said}"
    );
    call(
        &tools,
        "draw_circuit",
        json!({
            "parts": [
                { "reference": "U1", "symbol": "Small:AMP4" },
                { "reference": "R1", "symbol": "Small:R", "value": "10k", "footprint": "Small:R_0402" },
            ],
            "nets": [
                { "name": "SENSE", "pins": ["R1.1", "U1.IN"] },
                { "name": "OUT", "pins": ["R1.2", "U1.OUT"] },
                { "name": "GND", "pins": ["U1.3", "U1.4"] },
            ],
        }),
    );
    call(&tools, "update_board", json!({}));
    call(&tools, "set_outline", json!({ "width_mm": 30, "height_mm": 20 }));
    call(&tools, "place_parts", json!({}));
    call(&tools, "add_area", json!({ "net": "GND", "layers": ["In1.Cu"] }));
    call(&tools, "route_nets", json!({}));
    let overview = call(&tools, "overview", json!({}));
    assert!(overview.contains("In1.Cu (ground), In2.Cu (power)"), "{overview}");
    assert!(
        overview.contains("Stackup: F.Cu 35 µm, 0.21 mm, In1.Cu 15.2 µm"),
        "{overview}"
    );

    propose(&view, &tools, cx);
    let shown = stand(&view, cx);
    assert_eq!((shown.1[0], shown.1[1], shown.1[3], shown.1[4]), (4, 2, 1, 2));
    assert!(shown.1[2] > 0);
    show(&view, cx, false);
    assert_eq!(stand(&view, cx), before);
    accept(&view, cx);
    assert_eq!(stand(&view, cx), shown);
    step(&view, cx, true);
    assert_eq!(stand(&view, cx), (true, [2, 0, 0, 0, 0]));
    step(&view, cx, false);
    assert_eq!(stand(&view, cx), shown);
    save(&view, cx);

    let again = open_design(&file).unwrap();
    let board = &again.board;
    let counts = [
        board.copper().count(),
        board.footprints.len(),
        board.tracks.len(),
        board.zones.len(),
        2,
    ];
    assert_eq!(counts, shown.1);
    view.read_with(cx, |this, _| assert_eq!(board.stackup, this.design.board.stackup));
}

/// How much of the canvas the board takes across, or `None` if some of it is out of sight.
fn share_of_view(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<f64> {
    view.read_with(cx, |this, cx| {
        let (board, eye) = (this.design.scene.outline, &this.board_canvas.read(cx).drawer().eye);
        let (low, high) = (eye.on_canvas(board.min), eye.on_canvas(board.max));
        let inside = (0..2).all(|i| low[i] >= 0. && high[i] <= CANVAS[i]);
        inside.then_some((high[0] - low[0]) / CANVAS[0])
    })
}

const CANVAS: [f64; 2] = [900., 600.];

#[gpui::test]
fn a_board_proposed_for_an_empty_project_is_all_in_view(cx: &mut TestAppContext) {
    for layers in [None, Some(4)] {
        let folder = Project::new();
        let file = empty(&folder);
        let (view, cx) = open(open_design(&file).unwrap(), cx);
        let look = |change: fn(&mut crate::drawings::eye::Eye), cx: &mut VisualTestContext| {
            view.update(cx, |this, cx| {
                this.update_board(cx, |b| {
                    b.eye.still = true;
                    change(&mut b.eye);
                });
            });
        };
        look(|eye| _ = eye.next(CANVAS.map(|v| v as u32), 1.), cx);
        view.update(cx, |this, _| {
            this.file = Some(file.clone());
            this.parts.places = folder.places();
        });
        let (tools, ..) = reader_of(&view, cx);
        if let Some(layers) = layers {
            call(&tools, "set_layers", json!({ "copper_layers": layers }));
        }
        call(&tools, "set_outline", json!({ "width_mm": 30, "height_mm": 20 }));
        propose(&view, &tools, cx);
        let first = share_of_view(&view, cx);
        assert!(first.is_some_and(|share| share > 0.8), "{layers:?}: {first:?}");

        // Fitting goes by the board that is there now, before it is accepted and after.
        for accepted in [false, true] {
            if accepted {
                accept(&view, cx);
            }
            look(|eye| eye.zoom_at([0., 0.], 8.), cx);
            assert_eq!(share_of_view(&view, cx), None);
            look(|eye| eye.fit(), cx);
            assert_eq!(share_of_view(&view, cx), first, "{layers:?}, accepted: {accepted}");
        }
    }
}

/// A board without a stackup, with R1 on it and a track of net A on the back with a via at its end.
fn with_track(folder: &Project) -> PathBuf {
    let file = folder.path().join("t.kicad_pcb");
    let track = r#"(segment (start 5 20) (end 30 20) (width 0.3) (layer "B.Cu") (net "A") (uuid "t1"))
        (via (at 5 20) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "A") (uuid "v1")))"#;
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.strip_suffix(')').unwrap().to_owned() + track).unwrap();
    file
}

#[gpui::test]
fn a_board_with_tracks_gets_a_stackup_and_keeps_its_steps(cx: &mut TestAppContext) {
    let folder = Project::new();
    let file = with_track(&folder);
    let (view, cx) = open(open_design(&file).unwrap(), cx);
    view.update(cx, |this, _| {
        this.file = Some(file.clone());
        this.parts.places = folder.places();
    });
    // The user has moved something, which stays a step of its own.
    let nudge = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| {
            this.select(crate::workspace::Selection::Parts(vec![0]), false, cx);
            assert!(this.nudge_key("Right", cx));
            this.end_nudging();
        });
        cx.run_until_parked();
    };
    nudge(&view, cx);
    let place = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| this.design.board.footprints[0].place.at)
    };
    let (before, moved) = (stand(&view, cx), place(&view, cx));
    let (tools, ..) = reader_of(&view, cx);
    assert!(call(&tools, "overview", json!({})).contains("Stackup: none"));
    call(
        &tools,
        "set_layers",
        json!({ "copper_layers": 4, "inner": ["plane", "signal"] }),
    );
    call(
        &tools,
        "move_parts",
        json!({ "parts": [{ "part": "R1", "x_mm": 20, "y_mm": 12 }] }),
    );
    propose(&view, &tools, cx);
    let shown = stand(&view, cx);
    assert_eq!((before.1[0], shown.1[0], shown.1[2]), (2, 4, 1));
    let marks = view.read_with(cx, |this, _| this.proposal_marks());
    assert_eq!(marks.len(), 4, "the sides of a box round R1, which alone has moved");

    // An undo goes back to the board as it is, with its own steps.
    step(&view, cx, true);
    assert_eq!((stand(&view, cx), place(&view, cx)), (before, moved));
    show(&view, cx, true);
    show(&view, cx, false);
    accept(&view, cx);
    nudge(&view, cx);
    assert_eq!(stand(&view, cx), shown);
    for _ in 0..3 {
        step(&view, cx, true);
    }
    assert_eq!(stand(&view, cx), before);
    assert_ne!(place(&view, cx), moved);
    for _ in 0..3 {
        step(&view, cx, false);
    }
    assert_eq!(stand(&view, cx), shown);
    save(&view, cx);
    let saved = ecad_kicad::load_board(&file).unwrap().board;
    assert_eq!(
        (saved.copper().count(), saved.tracks[0].layer.0, saved.stackup.len()),
        (4, 3, 10)
    );
    assert_eq!(&*saved.layers[1].name, "In1.Cu");

    // And back to what was there at first, saved as that.
    for _ in 0..3 {
        step(&view, cx, true);
    }
    save(&view, cx);
    let saved = ecad_kicad::load_board(&file).unwrap().board;
    assert_eq!(
        (saved.copper().count(), saved.tracks[0].layer.0, saved.stackup.len()),
        (2, 1, 0)
    );
}

#[gpui::test]
fn what_is_on_a_layer_that_would_go_is_named(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&with_track(&folder)).unwrap(), cx);
    let (tools, ..) = reader_of(&view, cx);
    call(&tools, "set_layers", json!({ "copper_layers": 4 }));
    call(&tools, "add_area", json!({ "net": "A", "layers": ["In2.Cu"] }));
    let why = tools.call("set_layers", &json!({ "copper_layers": 2 })).unwrap_err();
    assert!(
        why.contains("In1.Cu, In2.Cu would go, with") && why.contains("area"),
        "{why}"
    );
}
