//! Dragging corners, legs and vias that are on the board.

mod common;

use common::sketch::{At, at, pad, track, via};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::Item;
use ecad_model::*;
use ecad_route::*;

fn options(mode: Mode) -> DragOptions {
    DragOptions {
        layer: TOP,
        mode,
        reach: 0,
    }
}

fn take(board: &Board, from: At, mode: Mode) -> Drag {
    Drag::start(world(board), at(from), options(mode)).unwrap()
}

/// The places that the new tracks lead through.
fn dragged(board: &Board, from: At, to: At, mode: Mode) -> Vec<Point> {
    let new = take(board, from, mode).move_to(at(to));
    assert!(new.arrives, "{new:?}");
    through(&new.laid.tracks)
}

/// Up, across and down again.
fn bridge() -> Board {
    let places = [(0.0, 0.0), (2.0, 2.0), (8.0, 2.0), (10.0, 0.0)];
    with_tracks(places.windows(2).map(|w| track(1, 0, w[0], w[1])).collect())
}

fn is_even(track: &Track) -> bool {
    let d = ends(track).1 - ends(track).0;
    d.x == 0 || d.y == 0 || d.x.abs() == d.y.abs()
}

#[test]
fn a_leg_keeps_its_direction_and_its_neighbours_follow() {
    let up = dragged(&bridge(), (5.0, 2.0), (6.0, 3.0), Mode::WalkAround);
    assert_eq!(up, places(&[(0.0, 0.0), (3.0, 3.0), (7.0, 3.0), (10.0, 0.0)]));
    let down = dragged(&bridge(), (5.0, 2.0), (5.0, 1.0), Mode::Stop);
    assert_eq!(down, places(&[(0.0, 0.0), (1.0, 1.0), (9.0, 1.0), (10.0, 0.0)]));
    // Its neighbours are used up, and new ones lead the other way.
    let under = dragged(&bridge(), (5.0, 2.0), (5.0, -1.0), Mode::Stop);
    assert_eq!(under, places(&[(0.0, 0.0), (1.0, -1.0), (9.0, -1.0), (10.0, 0.0)]));
}

#[test]
fn a_slanted_leg_stays_exactly_slanted() {
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (2.0, 0.0)),
        track(1, 0, (2.0, 0.0), (6.0, 4.0)),
        track(1, 0, (6.0, 4.0), (6.0, 9.0)),
    ]);
    let mut drag = take(&board, (4.0, 2.0), Mode::Stop);
    let new = drag.move_to(Point::new(3_333_333, 2_777_778));
    assert_eq!(new.laid.tracks.len(), 3);
    assert!(new.laid.tracks.iter().all(is_even), "{new:?}");
}

#[test]
fn a_leg_between_two_pads_leaves_them_at_a_slant() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))]);
    board.tracks = vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))].into();
    let new = dragged(&board, (5.0, 0.0), (5.0, 1.0), Mode::Stop);
    assert_eq!(new, places(&[(0.0, 0.0), (1.0, 1.0), (9.0, 1.0), (10.0, 0.0)]));
}

#[test]
fn a_leg_stops_before_it_folds_back() {
    // The leg goes up from a slant that is only 1 mm wide, and on to the left.
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (1.0, 1.0)),
        track(1, 0, (1.0, 1.0), (1.0, 2.0)),
        track(1, 0, (1.0, 2.0), (0.0, 3.0)),
    ]);
    let new = take(&board, (1.0, 1.5), Mode::Stop).move_to(at((-9.0, 1.5)));
    let headings = through(&new.laid.tracks);
    for corner in headings.windows(3) {
        let (a, b) = (corner[1] - corner[0], corner[2] - corner[1]);
        assert!(a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64 >= 0.0, "{new:?}");
    }
    assert!(!new.arrives);
}

#[test]
fn a_corner_does_not_leave_a_dead_end() {
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (5.0, 0.0)),
        track(1, 0, (5.0, 0.0), (5.0, 5.0)),
    ]);
    // Both tracks would come to it from the same side.
    let mut drag = take(&board, (5.0, 0.0), Mode::WalkAround);
    assert!(!drag.move_to(at((-3.0, -3.0))).arrives);
    assert!(drag.move_to(at((1.0, 5.0))).arrives);
}

#[test]
fn the_end_of_a_track_stays_on_its_pad() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))]);
    board.tracks = vec![track(1, 0, (0.55, 0.0), (10.0, 0.0))].into();
    let missing = |board: &Board| Connectivity::new(board).lines().count();
    let mut drag = take(&board, (0.55, 0.0), Mode::Stop);
    let new = drag.move_to(at((0.55, 1.0)));
    let after = drag.command().unwrap().on(&board).unwrap().board;
    assert_eq!((missing(&board), missing(&after)), (0, 0), "{new:?}");
}

#[test]
fn a_leg_stops_at_what_is_in_its_way() {
    let mut board = with_pads(vec![pad(2, (5.0, 4.0))]);
    board.tracks = bridge().tracks;
    // The pad is beside the pointer, and what counts is where the leg would be.
    let (mut drag, there) = (take(&board, (5.0, 2.0), Mode::WalkAround), at((3.0, 3.5)));
    let new = drag.move_to(there);
    assert!(!new.arrives);
    let told = drag.in_the_way(there);
    assert_eq!((told.len(), told[0].kind), (1, ClashKind::Copper));
    // Half the pad, the clearance and half the track are left between them.
    let y = through(&new.laid.tracks)[1].y;
    assert!((mm(3.2) - 4..=mm(3.2)).contains(&y), "{y}");
    let marked = take(&board, (5.0, 2.0), Mode::Mark).move_to(at((5.0, 3.3)));
    assert_eq!((marked.arrives, marked.clashes.len()), (true, 1));
    assert_eq!(marked.clashes[0].found, mm(0.1));
}

#[test]
fn a_corner_goes_where_the_pointer_is_and_round_things() {
    let mut board = with_pads(vec![pad(2, (3.0, 1.0))]);
    board.tracks = vec![track(1, 0, (0.0, 0.0), (5.0, 0.0)), track(1, 0, (5.0, 0.0), (5.0, 5.0))].into();
    let plain = dragged(&board, (5.0, 0.0), (6.0, -1.0), Mode::Stop);
    assert_eq!((plain[0], *plain.last().unwrap()), (at((0.0, 0.0)), at((5.0, 5.0))));
    assert!(plain.contains(&at((6.0, -1.0))));
    let new = take(&board, (5.0, 0.0), Mode::WalkAround).move_to(at((3.0, 2.5)));
    assert!(new.arrives && new.laid.tracks.iter().all(is_even), "{new:?}");
    assert_eq!(new.replaced, [Item::Track(0), Item::Track(1)]);
}

/// Four tracks and a via on two layers.
fn crossing() -> Board {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(2, (7.0, 1.0))]);
    board.vias = vec![via(1, (0, 3), (5.0, 0.0))].into();
    board.tracks = vec![
        track(1, 0, (0.0, 0.0), (5.0, 0.0)),
        track(1, 3, (5.0, 0.0), (5.0, 6.0)),
        track(1, 3, (5.0, 6.0), (9.0, 6.0)),
    ]
    .into();
    board
}

#[test]
fn a_via_takes_its_tracks_along_on_all_layers() {
    let board = crossing();
    let mut drag = take(&board, (5.0, 0.0), Mode::WalkAround);
    let new = drag.move_to(at((4.0, 2.0)));
    assert!(new.arrives);
    assert_eq!(new.laid.vias[0].at, at((4.0, 2.0)));
    assert_eq!(new.replaced.last(), Some(&Item::Via(0)));
    let after = drag.command().unwrap().on(&board).unwrap().board;
    let missing = |board: &Board| Connectivity::new(board).lines().count();
    assert_eq!((after.vias.len(), missing(&after)), (1, missing(&board)));
    // Where there is no room for it, it stays beside the pad.
    let near = drag.move_to(at((6.8, 1.0)));
    let apart = near.laid.vias[0].at.distance(at((7.0, 1.0)));
    assert!((mm(1.0) as f64..mm(1.1) as f64).contains(&apart), "{apart}");
}

#[test]
fn every_track_of_a_junction_follows_and_branches_stay() {
    let mut board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (5.0, 0.0)),
        track(1, 0, (5.0, 0.0), (9.0, 0.0)),
        track(1, 0, (5.0, 0.0), (5.0, 5.0)),
        // Joins the first in its middle.
        track(1, 0, (2.0, 0.0), (2.0, -4.0)),
    ]);
    let mut drag = take(&board, (5.0, 0.0), Mode::Stop);
    let new = drag.move_to(at((5.0, 1.0)));
    assert_eq!(new.replaced, [Item::Track(0), Item::Track(1), Item::Track(2)]);
    assert!(
        new.laid.tracks.contains(&track(1, 0, (2.0, 0.0), (0.0, 0.0))),
        "{new:?}"
    );
    board = drag.command().unwrap().on(&board).unwrap().board;
    let places = [(0.0, 0.0), (9.0, 0.0), (5.0, 5.0), (2.0, -4.0), (5.0, 1.0)];
    let ends: Vec<_> = board.tracks.iter().map(ends).flat_map(|(a, b)| [a, b]).collect();
    assert!(places.iter().all(|&p| ends.contains(&at(p))), "{ends:?}");
}

#[test]
fn a_stub_within_a_via_goes_and_an_arc_beside_its_middle_stays_joined() {
    let arc = bow((0.2, 0.0), (3.0, 1.0), (6.0, 0.0));
    let mut board = with_tracks(vec![track(1, 0, (0.0, 0.0), (0.2, 0.0)), arc]);
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    let new = take(&board, (0.0, 0.0), Mode::Stop).move_to(at((0.2, -2.0)));
    assert_eq!(new.replaced, [Item::Track(0), Item::Via(0)]);
    assert_eq!(new.laid.tracks, [track(1, 0, (0.2, 0.0), (0.2, -2.0))]);
}

#[test]
fn short_tracks_that_hang_on_one_another_follow_as_one() {
    // The second begins just outside the ring, so that it touches it too.
    let mut board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (0.31, 0.0)),
        track(1, 0, (0.31, 0.0), (4.0, 0.0)),
    ]);
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    let new = take(&board, (0.0, 0.0), Mode::Stop).move_to(at((-1.0, 0.0)));
    assert_eq!(new.laid.tracks, [track(1, 0, (4.0, 0.0), (-1.0, 0.0))]);
    assert_eq!(new.replaced, [Item::Track(0), Item::Track(1), Item::Via(0)]);
}

#[test]
fn a_track_that_begins_just_beside_a_via_leaves_no_dead_end() {
    // The first is all within the ring, and the second begins a little outside it.
    let mut board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (0.25, 0.0)),
        track(1, 0, (0.32, 0.01), (4.0, 0.01)),
    ]);
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    let new = take(&board, (0.0, 0.0), Mode::Stop).move_to(at((4.0, -3.0)));
    assert_eq!(new.laid.tracks, [track(1, 0, (4.0, 0.01), (4.0, -3.0))]);
    assert_eq!(new.replaced, [Item::Track(0), Item::Track(1), Item::Via(0)]);
}

#[test]
fn a_short_track_between_two_arcs_stays_joined_to_both() {
    let board = with_tracks(vec![
        bow((1.0, -1.0), (0.293, -0.707), (0.0, 0.0)),
        track(1, 0, (0.0, 0.0), (0.0, 0.2)),
        bow((0.0, 0.2), (0.293, 0.907), (1.0, 1.2)),
    ]);
    let new = take(&board, (0.0, 0.0), Mode::Stop).move_to(at((-2.0, 0.0)));
    let led_to: Vec<Point> = new.laid.tracks.iter().flat_map(|t| [ends(t).0, ends(t).1]).collect();
    assert_eq!(new.replaced, [Item::Track(1)]);
    assert!(
        led_to.contains(&at((0.0, 0.0))) && led_to.contains(&at((0.0, 0.2))),
        "{led_to:?}"
    );
}

#[test]
fn what_cannot_be_dragged_says_why() {
    let why = |board: &Board, p| Drag::start(world(board), at(p), options(Mode::Stop)).err();
    let mut board = crossing();
    assert_eq!(why(&board, (0.0, 3.0)), Some(NoDrag::Nothing));
    assert_eq!(why(&board, (0.0, 0.0)), Some(NoDrag::Nothing));
    let locked = Track {
        locked: true,
        ..board.tracks[0]
    };
    board.tracks = vec![locked].into();
    assert_eq!(why(&board, (2.0, 0.0)), Some(NoDrag::Locked));
    // A via is still free, and only gets a new track to the end of the locked one.
    let new = take(&board, (5.0, 0.0), Mode::Stop).move_to(at((6.0, 0.0)));
    assert_eq!(new.laid.tracks, [track(1, 0, (5.0, 0.0), (6.0, 0.0))]);
    assert_eq!(new.replaced, [Item::Via(0)]);
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    board.tracks = Vec::new().into();
    let on_bottom = DragOptions {
        layer: BOTTOM,
        ..options(Mode::Stop)
    };
    let refused = Drag::start(world(&board), at((0.0, 0.0)), on_bottom).err();
    assert_eq!(refused, Some(NoDrag::Held));
}

#[test]
fn nothing_changes_until_it_has_moved() {
    let board = bridge();
    let mut drag = take(&board, (2.0, 2.0), Mode::WalkAround);
    assert!(drag.command().is_none());
    assert_eq!(drag.move_to(at((2.0, 2.0))).replaced, []);
    assert!(drag.command().is_none());
    drag.move_to(at((3.0, 4.0)));
    assert!(drag.command().is_some());
}

/// No track holds it back, so it could jump over the edge.
#[test]
fn a_via_without_tracks_stays_on_the_board() {
    let mut board = with_edge();
    board.vias = vec![via(1, (0, 3), (0.0, 0.0))].into();
    for mode in [Mode::Stop, Mode::WalkAround] {
        let mut drag = take(&board, (0.0, 0.0), mode);
        for x in [3.0, 8.0] {
            drag.move_to(at((x, 0.0)));
        }
        let dragged = drag.move_to(at((9.0, 0.0)));
        let x = to_mm(dragged.laid.vias[0].at.x);
        assert!((4.19..=4.2).contains(&x), "{mode:?} ends at {x}");
        // Walking round things it is there once it is as near as there is room.
        assert_eq!(dragged.arrives, mode == Mode::WalkAround);
        assert!(drag.move_to(at((-3.0, 1.0))).arrives);
    }
    // One that lies beside the board can be brought onto it.
    board.vias = vec![via(1, (0, 3), (8.0, 0.0))].into();
    let mut drag = take(&board, (8.0, 0.0), Mode::WalkAround);
    assert!(drag.move_to(at((9.0, 0.0))).arrives && drag.move_to(at((0.0, 0.0))).arrives);
}

/// The two halves of a pair, "D_P" over "D_N", 0.4 mm apart from middle to middle, up, across and down.
fn pair_of_bridges(apart: f64) -> Board {
    let outer = [(0.0, 0.0), (0.0, 2.0 + apart), (10.0, 2.0 + apart), (10.0, 0.0)];
    let inner = [(apart, 0.0), (apart, 2.0), (10.0 - apart, 2.0), (10.0 - apart, 0.0)];
    let mut tracks: Vec<Track> = outer.windows(2).map(|w| track(1, 0, w[0], w[1])).collect();
    tracks.extend(inner.windows(2).map(|w| track(2, 0, w[0], w[1])));
    let mut board = with_tracks(tracks);
    let nets = std::sync::Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    board
}

#[test]
fn a_leg_of_a_pair_takes_the_other_half_along() {
    let board = pair_of_bridges(0.4);
    let mut drag = take(&board, (5.0, 2.4), Mode::WalkAround);
    let new = drag.move_to(at((5.0, 3.4)));
    assert!(new.arrives, "{new:?}");
    let of = |net| {
        new.laid
            .tracks
            .iter()
            .filter(|t| t.net == NetId(net))
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        through(&of(1)),
        places(&[(0.0, 0.0), (0.0, 3.4), (10.0, 3.4), (10.0, 0.0)])
    );
    assert_eq!(
        through(&of(2)),
        places(&[(0.4, 0.0), (0.4, 3.0), (9.6, 3.0), (9.6, 0.0)])
    );
    assert_eq!(new.replaced.len(), 6);
    // Towards the other half as well: it moves out of the way first.
    let down = take(&board, (5.0, 2.4), Mode::WalkAround).move_to(at((5.0, 1.4)));
    assert!(down.arrives, "{down:?}");
    let inner = down
        .laid
        .tracks
        .iter()
        .filter(|t| t.net == NetId(2))
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(
        through(&inner),
        places(&[(0.4, 0.0), (0.4, 1.0), (9.6, 1.0), (9.6, 0.0)])
    );
    let after = drag.command().unwrap().on(&board).unwrap().board;
    assert_eq!(after.tracks.len(), 6);
}

#[test]
fn halves_far_apart_are_dragged_alone() {
    let new = take(&pair_of_bridges(2.0), (5.0, 4.0), Mode::WalkAround).move_to(at((5.0, 5.0)));
    assert!(new.laid.tracks.iter().all(|t| t.net == NetId(1)));
    assert_eq!(new.replaced.len(), 3);
}
