//! What a route and a drag tell the user on the way.

mod common;

use std::sync::Arc;

use common::sketch::{at, pad, part, track, via};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::{Command, History};
use ecad_model::*;
use ecad_route::{Corners, *};

#[test]
fn the_places_to_go_to_are_those_that_the_start_is_not_joined_to() {
    let pads = [(0.0, 0.0), (4.0, 0.0), (9.0, 0.0), (0.0, 20.0)];
    let parts = pads
        .iter()
        .map(|&place| Arc::new(part(place, vec![pad(1, (0.0, 0.0))])));
    let board = Board {
        footprints: Arc::new(parts.collect()),
        ..with_tracks(vec![track(1, 0, (0.0, 0.0), (4.0, 0.0))])
    };
    let connected = Connectivity::new(&board);
    let mut targets = start(&board, (0.0, 0.0)).targets(&connected);
    targets.sort_unstable();
    assert_eq!(targets, places(&[(0.0, 20.0), (9.0, 0.0)]));
    // From the pad that is alone, both ends of the way to the other two are open.
    assert!(!start(&board, (9.0, 0.0)).targets(&connected).contains(&at((9.0, 0.0))));
    assert_eq!(start(&board, (2.0, 7.0)).targets(&connected), vec![]);
}

#[test]
fn what_is_under_the_pointer_and_cannot_be_reached_is_told() {
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(2, (6.0, 0.0))]);
    let mut route = start(&board, (0.0, 0.0));
    route.move_to(at((3.0, 0.0)));
    assert_eq!(route.in_the_way(), vec![]);
    assert!(!route.move_to(at((6.0, 0.0))).arrives);
    let told = route.in_the_way();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].kind, told[0].wanted), (ClashKind::Copper, route.clearance()));
}

#[test]
fn the_length_goes_along_the_middle_of_lines_and_arcs() {
    let mut laid = Laid {
        tracks: vec![track(1, 0, (0.0, 0.0), (3.0, 4.0))],
        vias: vec![],
    };
    assert_eq!(laid.length(), 5e6);
    // Half a circle with a radius of 2 mm.
    laid.tracks.push(bow((0.0, 0.0), (2.0, 2.0), (4.0, 0.0)));
    assert!((laid.length() - 5e6 - std::f64::consts::PI * 2e6).abs() < 1.0);
}

#[test]
fn the_layer_to_come_is_known_until_the_click() {
    let mut route = start(&board(), (0.0, 0.0));
    route.set_corners(Corners::Ninety);
    route.move_to(at((5.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    assert_eq!((route.layer(), route.next_layer()), (TOP, Some(BOTTOM)));
    route.fix();
    assert_eq!((route.layer(), route.next_layer()), (BOTTOM, None));
}

#[test]
fn a_step_is_called_what_was_done() {
    let mut board = with_tracks(vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))]);
    board.vias = Arc::new(vec![via(2, (0, 3), (0.0, 9.0))]);
    let name = |command: &Command| {
        let mut history = History::new(board.clone());
        history.apply(command).unwrap();
        history.labels().last().unwrap().to_owned()
    };
    let mut route = start(&board, (0.0, 0.0));
    route.move_to(at((3.0, 5.0)));
    route.fix();
    assert_eq!(name(&route.command().unwrap()), "Route track");
    let options = DragOptions {
        layer: TOP,
        mode: Mode::WalkAround,
        reach: 0,
    };
    for (from, to, step) in [
        ((5.0, 0.0), (5.0, 2.0), "Drag track"),
        ((0.0, 9.0), (3.0, 9.0), "Drag via"),
    ] {
        let mut drag = Drag::start(world(&board), at(from), options).unwrap();
        drag.move_to(at(to));
        assert_eq!(name(&drag.command().unwrap()), step);
    }
}

#[test]
fn the_grid_holds_where_there_is_nothing_to_end_on() {
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (6.03, 0.02))]);
    let mut route = start(&board, (0.0, 0.0));
    route.set_aim(mm(0.1), mm(0.5).into());
    assert_eq!(route.move_to(at((2.9, -2.2))).end, at((3.0, -2.0)));
    let grid = Grid {
        step: mm(0.5),
        origin: at((0.1, 0.2)),
    };
    route.set_aim(mm(0.1), grid);
    assert_eq!(route.move_to(at((2.9, -2.2))).end, at((3.1, -2.3)));
    // A pad is taken in its middle, wherever that is.
    let preview = route.move_to(at((6.1, 0.1)));
    assert_eq!((preview.end, preview.on.is_some()), (at((6.03, 0.02)), true));
}
