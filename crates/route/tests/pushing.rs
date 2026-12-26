//! Pushing tracks and vias of other nets aside while laying and dragging, checked by the design rule check.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, line, on, pad, part, track, via};
use common::*;
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_edit::{Command, History};
use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// Pads and tracks on the board of the other tests.
fn board_of(pads: Vec<Pad>, tracks: Vec<Track>, vias: Vec<Via>) -> Board {
    Board {
        footprints: Arc::new(vec![Arc::new(part((0.0, 0.0), pads))]),
        tracks: Arc::new(tracks),
        vias: Arc::new(vias),
        ..board()
    }
}

/// A line of the net "2" from one pad to another at y = 2 mm, across the way up from a pad of "1".
fn across() -> Board {
    board_of(
        vec![
            pad(1, (0.0, 0.0)),
            pad(2, (-5.0, 2.0)),
            pad(2, (5.0, 2.0)),
            pad(1, (0.0, 5.0)),
        ],
        vec![track(2, 0, (-5.0, 2.0), (5.0, 2.0))],
        vec![],
    )
}

fn pushing() -> Options {
    Options {
        mode: Mode::Push,
        ..Options::on(TOP)
    }
}

/// Lays a route from one place to another with one click, and gives the board with it.
fn laid(board: &Board, from: At, to: At) -> (Command, Board) {
    let mut route = start_with(board, from, pushing());
    let preview = route.move_to(at(to));
    assert!(preview.arrives, "{preview:?}");
    route.fix();
    let command = route.command().expect("something laid");
    let after = command.on(board).expect("a command that fits").board;
    (command, after)
}

/// What the design rule check finds that is about room between things.
fn too_close(board: &Board) -> Vec<Finding> {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let rules = Rules::new(board, &DesignSettings::default(), none);
    let checked = Checked::new(rules, &Progress::default()).expect("not stopped");
    let about_room = [
        Kind::Clearance,
        Kind::Short,
        Kind::HoleClearance,
        Kind::HoleToHole,
        Kind::TracksCrossing,
    ];
    let found = checked.findings().into_iter().filter(|f| about_room.contains(&f.kind));
    found.collect()
}

#[test]
fn a_track_in_the_way_is_pushed_and_keeps_its_clearance_and_its_ends() {
    let board = across();
    let (_, after) = laid(&board, (0.0, 0.0), (0.0, 5.0));
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    let joined = Connectivity::new(&after);
    assert_eq!(joined.missing_on(NetId(1)), 0);
    assert_eq!(joined.missing_on(NetId(2)), 0);
    // It went round the far end of the new track, which reaches the pad at the top.
    let net_2: Vec<&Track> = after.tracks.iter().filter(|t| t.net == NetId(2)).collect();
    assert!(net_2.len() > 1, "{net_2:?}");
}

#[test]
fn what_is_pushed_is_shown_while_laying() {
    let mut route = start_with(&across(), (0.0, 0.0), pushing());
    let preview = route.move_to(at((0.0, 3.0)));
    assert!(preview.arrives);
    assert_eq!(preview.replaced, vec![ecad_edit::Item::Track(0)]);
    let lowest = preview.pushed.tracks.iter().flat_map(|t| [ends(t).0.y, ends(t).1.y]);
    // The pushed line goes over the end of the head, which is at 3 mm, at least 0.4 mm further up.
    assert!(lowest.max().unwrap() >= mm(3.4));
    // Back down, it springs back.
    let preview = route.move_to(at((0.0, 1.0)));
    assert!(preview.pushed.tracks.is_empty() && preview.replaced.is_empty());
}

#[test]
fn undo_puts_back_exactly_what_was_pushed() {
    let board = across();
    let (command, after) = laid(&board, (0.0, 0.0), (0.0, 5.0));
    let mut history = History::new(board.clone());
    history.apply(&command).unwrap();
    assert_eq!(history.board().tracks, after.tracks);
    history.undo();
    assert_eq!(history.board().tracks, board.tracks);
    assert_eq!(history.board().vias, board.vias);
}

#[test]
fn a_locked_track_stops_the_push_and_the_head_falls_back() {
    let mut board = across();
    // Above, and below the pad it starts on, so close to the edge that the line of "2" can go round neither.
    let corners = [(-6.5, -3.0), (6.5, -3.0), (6.5, 8.0), (-6.5, 8.0), (-6.5, -3.0)];
    board.shapes = Arc::new(corners.windows(2).map(|w| line(EDGE, 0, w[0], w[1])).collect());
    for y in [2.9, -0.9] {
        let mut locked = track(3, 0, (-6.2, y), (6.2, y));
        locked.locked = true;
        Arc::make_mut(&mut board.tracks).push(locked);
    }
    assert!(too_close(&board).is_empty());
    let mut route = start_with(&board, (0.0, 0.0), pushing());
    let preview = route.move_to(at((0.0, 5.0)));
    assert!(!preview.arrives);
    // The line of "2" can rise to 0.4 mm below the locked one, and the head to 0.4 mm below that, but no further.
    assert!(preview.end.y <= mm(2.1) && preview.end.y > mm(1.9), "{:?}", preview.end);
    route.fix();
    let after = route.command().unwrap().on(&board).unwrap().board;
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    assert!(after.tracks.iter().any(|t| t.locked && *t == board.tracks[1]));
}

#[test]
fn a_via_in_the_way_moves_and_its_tracks_follow() {
    let board = board_of(
        vec![pad(1, (0.0, 0.0)), pad(2, (-5.0, 2.0)), pad(1, (0.0, 5.0))],
        vec![
            track(2, 0, (-5.0, 2.0), (0.0, 2.0)),
            track(2, 3, (0.0, 2.0), (5.0, 2.0)),
        ],
        vec![via(2, (0, 3), (0.0, 2.0))],
    );
    let (_, after) = laid(&board, (0.0, 0.0), (0.0, 5.0));
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    let moved = after.vias.iter().find(|v| v.net == NetId(2)).unwrap();
    assert_ne!(moved.at, at((0.0, 2.0)));
    let joined = Connectivity::new(&after);
    assert_eq!(joined.missing_on(NetId(2)), 0);
}

#[test]
fn a_pushed_via_keeps_how_its_hole_is_closed() {
    let plugged = Cover {
        plugged: [Some(true), None],
        filled: Some(true),
        ..Cover::default()
    };
    let board = board_of(
        vec![pad(1, (0.0, 0.0)), pad(2, (-5.0, 2.0)), pad(1, (0.0, 5.0))],
        vec![
            track(2, 0, (-5.0, 2.0), (0.0, 2.0)),
            track(2, 3, (0.0, 2.0), (5.0, 2.0)),
        ],
        vec![Via {
            cover: plugged,
            ..via(2, (0, 3), (0.0, 2.0))
        }],
    );
    let (_, after) = laid(&board, (0.0, 0.0), (0.0, 5.0));
    let moved = after.vias.iter().find(|v| v.net == NetId(2)).unwrap();
    assert_ne!(moved.at, at((0.0, 2.0)));
    assert_eq!(moved.cover, plugged);
}

#[test]
fn a_dragged_leg_pushes_a_track_beside_it() {
    let board = board_of(
        vec![
            pad(1, (-6.0, 0.0)),
            pad(1, (6.0, 0.0)),
            pad(2, (-6.0, 3.0)),
            pad(2, (6.0, 3.0)),
        ],
        vec![
            track(1, 0, (-6.0, 0.0), (6.0, 0.0)),
            track(2, 0, (-6.0, 3.0), (6.0, 3.0)),
        ],
        vec![],
    );
    let options = DragOptions {
        layer: TOP,
        mode: Mode::Push,
        reach: 0,
    };
    let mut drag = Drag::start(world(&board), at((0.0, 0.0)), options).unwrap();
    let dragged = drag.move_to(at((0.0, 2.8)));
    assert!(dragged.arrives, "{dragged:?}");
    assert!(dragged.replaced.contains(&ecad_edit::Item::Track(1)));
    let after = drag.command().unwrap().on(&board).unwrap().board;
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    let joined = Connectivity::new(&after);
    assert_eq!((joined.missing_on(NetId(1)), joined.missing_on(NetId(2))), (0, 0));
}

#[test]
fn a_drag_that_cannot_push_stays_where_it_last_could_be() {
    let mut board = board_of(
        vec![pad(1, (-6.0, 0.0)), pad(1, (6.0, 0.0))],
        vec![
            track(1, 0, (-6.0, 0.0), (6.0, 0.0)),
            track(2, 0, (-7.0, 3.0), (7.0, 3.0)),
        ],
        vec![],
    );
    Arc::make_mut(&mut board.tracks)[1].locked = true;
    let options = DragOptions {
        layer: TOP,
        mode: Mode::Push,
        reach: 0,
    };
    let mut drag = Drag::start(world(&board), at((0.0, 0.0)), options).unwrap();
    assert!(drag.move_to(at((0.0, 2.0))).arrives);
    let stuck = drag.move_to(at((0.0, 2.9)));
    assert!(!stuck.arrives);
    let after = drag.command().unwrap().on(&board).unwrap().board;
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}

#[test]
fn a_via_pushed_onto_another_of_its_net_pushes_that_one_too() {
    let board = board_of(
        vec![pad(1, (0.0, 0.0)), pad(1, (0.0, 5.0))],
        vec![],
        vec![via(2, (0, 3), (0.0, 2.0)), via(2, (0, 3), (-1.0, 2.0))],
    );
    let (_, after) = laid(&board, (0.0, 0.0), (0.0, 5.0));
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    assert!(after.vias.iter().all(|v| v.at != at((-1.0, 2.0))), "{:?}", after.vias);
}

#[test]
fn a_dragged_via_pushes_by_the_width_it_has_on_each_layer() {
    let below = |place| Pad {
        layers: on(&[3]),
        ..pad(2, place)
    };
    let wide_below = Via {
        others: vec![(on(&[3]), mm(1.6))],
        ..via(1, (0, 3), (0.0, 0.0))
    };
    let board = board_of(
        vec![below((-6.0, 3.0)), below((6.0, 3.0))],
        vec![track(2, 3, (-6.0, 3.0), (6.0, 3.0))],
        vec![wide_below.clone()],
    );
    let options = DragOptions {
        layer: TOP,
        mode: Mode::Push,
        reach: 0,
    };
    let mut drag = Drag::start(world(&board), at((0.0, 0.0)), options).unwrap();
    let dragged = drag.move_to(at((0.0, 2.5)));
    assert!(dragged.arrives, "{dragged:?}");
    let after = drag.command().unwrap().on(&board).unwrap().board;
    assert_eq!(
        (after.vias[0].at, &after.vias[0].others),
        (at((0.0, 2.5)), &wide_below.others)
    );
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    assert_eq!(Connectivity::new(&after).missing_on(NetId(2)), 0);
}

#[test]
fn a_via_that_differs_from_layer_to_layer_is_not_pushed() {
    let special = Via {
        others: vec![(on(&[0]), mm(1.6))],
        ..via(2, (0, 3), (0.0, 3.0))
    };
    let board = board_of(vec![pad(1, (0.0, 0.0))], vec![], vec![special.clone()]);
    let mut route = start_with(&board, (0.0, 0.0), pushing());
    let preview = route.move_to(at((0.0, 3.0)));
    assert!(!preview.arrives && preview.replaced.is_empty(), "{preview:?}");
    route.fix();
    let after = route
        .command()
        .map_or(board.clone(), |command| command.on(&board).unwrap().board);
    assert_eq!(after.vias.to_vec(), [special]);
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}
