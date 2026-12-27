//! Taking actions on a draft, taking them back, and taking them again on another board.

mod common;

use std::sync::{Arc, atomic::AtomicBool};

use common::{draft, sketch, take};
use ecad_actions::{Draft, Size, find};
use ecad_edit::{History, Outcome};
use ecad_model::*;
use ecad_route::{Watch, radius_of};
use serde_json::{Value, json};

#[test]
fn nets_are_routed_and_taken_away_again() {
    let mut draft = draft();
    assert_eq!(Size::of(draft.board()).open, 3);
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(done.said.starts_with("Routed 3 connections: "), "{}", done.said);
    let routed = Size::of(draft.board());
    assert_eq!(routed.open, 0);
    assert!(routed.tracks > mm(36.), "{routed:?}");

    take(&mut draft, "unroute", json!({ "nets": "2" })).unwrap();
    assert_eq!(Size::of(draft.board()).open, 1);
    assert_eq!(draft.undo().unwrap().kind.name, "unroute");
    assert_eq!(Size::of(draft.board()), routed);
    draft.undo().unwrap();
    assert!(draft.undo().is_none());
    assert_eq!(draft.board().tracks.len(), 0);
    assert!(draft.commands().is_empty());
}

#[test]
fn the_corners_of_nets_are_rounded() {
    let mut draft = draft();
    let none = take(&mut draft, "round_corners", json!({ "nets": ["1"] })).unwrap_err();
    assert_eq!(none, "No sharp corners between these tracks.");
    take(&mut draft, "route_nets", json!({})).unwrap();
    let nets = json!(["1", "2", "3"]);
    take(&mut draft, "round_corners", json!({ "nets": nets })).unwrap();
    let radii = |draft: &Draft| draft.board().tracks.iter().filter_map(radius_of).collect::<Vec<Nm>>();
    assert!(!radii(&draft).is_empty());
    assert_eq!(Size::of(draft.board()).open, 0);
    take(&mut draft, "round_corners", json!({ "nets": nets, "radius_mm": 0.2 })).unwrap();
    assert!(
        radii(&draft).iter().any(|radius| (radius - mm(0.2)).abs() < 100),
        "{:?}",
        radii(&draft)
    );
    take(&mut draft, "round_corners", json!({ "nets": nets, "radius_mm": 0 })).unwrap();
    assert!(radii(&draft).is_empty());
}

#[test]
fn an_area_is_filled_after_each_action() {
    let mut draft = draft();
    let area = json!({ "net": "2", "layers": ["L0", "L3"] });
    let done = take(&mut draft, "add_area", area.clone()).unwrap();
    assert_eq!(done.said, "Added an area of 2 on L0, L3.");
    assert_eq!(Size::of(draft.board()).open, 2);
    assert!(!draft.board().zones[0].fills.is_empty());
    let again = take(&mut draft, "add_area", area).unwrap_err();
    assert_eq!(again, "2 has an area on L0 already.");

    // Nothing joins the area on the last layer yet, so it has no copper there until it is stitched.
    let is_filled = |draft: &Draft| draft.board().zones[0].fills.iter().any(|fill| fill.layer == LayerId(3));
    assert!(!is_filled(&draft));
    take(&mut draft, "stitch", json!({ "net": "2", "pitch_mm": 3 })).unwrap();
    let vias = draft.board().vias.iter().filter(|via| via.net == NetId(2));
    assert!(vias.count() > 10 && is_filled(&draft));
}

#[test]
fn parts_go_to_their_places_and_locked_ones_stay() {
    let mut board = common::board();
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[1]).locked = true;
    let mut draft = Draft::new(board, DesignSettings::default()).unwrap();
    let parts = json!([
        { "part": "U1", "x_mm": -7, "y_mm": 1.5, "angle": 90, "side": "back" },
        { "part": "U2", "x_mm": 0, "y_mm": 0 },
    ]);
    let done = take(&mut draft, "move_parts", json!({ "parts": parts })).unwrap();
    assert_eq!(
        (done.said.as_str(), &done.left[..]),
        ("Moved U1.", &["Locked: U2".to_owned()][..])
    );
    let [moved, kept] = &draft.board().footprints[..] else {
        panic!()
    };
    assert_eq!(
        (moved.place.at, moved.place.angle, moved.side),
        (sketch::at((-7., 1.5)), 90., Side::Bottom)
    );
    assert_eq!(kept.place.at, sketch::at((6., 0.)));
    draft.undo().unwrap();
    assert_eq!(draft.board().footprints[0].place.at, sketch::at((-6., 0.)));
}

#[test]
fn a_draft_is_taken_over_as_one_step() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({})).unwrap();
    let parts = json!([{ "part": "U1", "x_mm": -7, "y_mm": 0 }]);
    take(&mut draft, "unroute", json!({ "nets": ["1", "3"] })).unwrap();
    take(&mut draft, "move_parts", json!({ "parts": parts })).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();

    let mut history = History::new(draft.base().clone());
    let mut outcomes: Vec<Outcome> = Vec::new();
    for command in draft.commands() {
        let board = outcomes.last().map_or(history.board(), |last| &last.board);
        outcomes.push(command.on(board).unwrap());
    }
    history.apply_as_one(&outcomes, "Accept draft");
    let same = |a: &Board, b: &Board| (&a.tracks, &a.vias, &a.footprints) == (&b.tracks, &b.vias, &b.footprints);
    assert!(same(history.board(), draft.board()));
    history.undo().unwrap();
    assert!(same(history.board(), draft.base()) && history.undo().is_none());
    history.redo().unwrap();
    assert!(same(history.board(), draft.board()));
}

#[test]
fn the_same_is_done_on_a_board_that_changed_since() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({ "nets": ["1"] })).unwrap();
    let mut board = common::board();
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[1]).place.at = sketch::at((4., 2.));
    let again = draft.again(board.clone(), Watch::default()).unwrap();
    assert_eq!((again.steps().len(), Size::of(again.board()).open), (1, 2));
    assert_eq!(again.base().footprints[1].place.at, sketch::at((4., 2.)));

    Arc::make_mut(&mut board.nets)[1].name = "other".into();
    let why = draft.again(board, Watch::default()).err().unwrap();
    assert_eq!(why, "route_nets: There is no net 1. Use find to look for it.");
}

#[test]
fn what_is_stopped_changes_nothing() {
    let mut draft = draft();
    let stop = AtomicBool::new(true);
    let watch = Watch {
        stop: Some(&stop),
        progress: None,
    };
    let area = json!({ "net": "2", "layers": "L0" });
    let why = draft.take(find("add_area").unwrap(), &area, watch).unwrap_err();
    assert_eq!(why, "Stopped. Nothing was changed.");
    assert!(draft.board().zones.is_empty() && draft.steps().is_empty());
}

#[test]
fn teardrops_that_are_there_are_not_added_again() {
    let mut draft = draft();
    take(&mut draft, "route_nets", json!({})).unwrap();
    let done = take(&mut draft, "add_teardrops", json!({})).unwrap();
    assert!(done.said.starts_with("Added "), "{}", done.said);
    let again = take(&mut draft, "add_teardrops", json!({})).unwrap_err();
    assert_eq!(again, "The teardrops here are up to date already.");
    // A track laid another way needs them anew.
    take(&mut draft, "unroute", json!({ "nets": "2" })).unwrap();
    assert!(take(&mut draft, "add_teardrops", json!({})).is_ok());
}

#[test]
fn names_are_placed_on_the_silkscreen_and_what_could_not_be_is_said() {
    let given = |parts: Value| json!({ "parts": parts });
    let mut draft = common::draft_with_names();
    let done = take(&mut draft, "place_names", given(json!(["U1"]))).unwrap();
    assert_eq!(done.said, "Placed 1 name.");
    let name = |draft: &Draft, part: usize| draft.board().footprints[part].properties[0].text.clone().unwrap();
    assert_ne!(name(&draft, 0), name(&draft, 1));
    assert_eq!(
        take(&mut draft, "place_names", json!({})).unwrap().said,
        "Placed 1 name."
    );
    let refused = [
        (json!({}), "The names are clear already."),
        (given(json!([])), "parts is empty. Leave it out to place all names."),
        (given(json!(["U9"])), "There is no part U9. There are U1, U2."),
    ];
    for (given, why) in refused {
        assert_eq!(take(&mut draft, "place_names", given).unwrap_err(), why);
    }
    // None of the parts of the other board has a text for its name.
    let none = take(&mut common::draft(), "place_names", json!({})).unwrap_err();
    assert_eq!(
        none,
        "No names to place. They're hidden, locked or not on the silkscreen."
    );
}
