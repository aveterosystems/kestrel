//! What laying a route does to old tracks, and finishing by itself.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::sketch::{At, at, on, pad, part, track, via};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::{Command, Item, New};
use ecad_model::*;
use ecad_route::*;

fn lay(board: &Board, from: At, clicks: &[At], removes_loops: bool) -> Board {
    let options = Options {
        removes_loops,
        ..Options::on(TOP)
    };
    let mut route = start_with(board, from, options);
    for &to in clicks {
        route.move_to(at(to));
        route.fix();
    }
    route.command().unwrap().on(board).unwrap().board
}

fn two_pads_with(tracks: Vec<Track>) -> Board {
    Board {
        tracks: Arc::new(tracks),
        ..with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0))])
    }
}

fn old_way() -> Vec<Track> {
    vec![
        track(1, 0, (0.0, 0.0), (0.0, 5.0)),
        track(1, 0, (0.0, 5.0), (10.0, 5.0)),
        track(1, 0, (10.0, 5.0), (10.0, 0.0)),
    ]
}

#[test]
fn an_old_way_between_the_same_two_places_goes() {
    let board = two_pads_with(old_way());
    let new = lay(&board, (0.0, 0.0), &[(10.0, 0.0)], true);
    assert_eq!(through(&new.tracks), places(&[(0.0, 0.0), (10.0, 0.0)]));
    assert_eq!(lay(&board, (0.0, 0.0), &[(10.0, 0.0)], false).tracks.len(), 4);
}

#[test]
fn an_old_way_with_a_via_in_it_goes_as_a_whole() {
    let mut board = two_pads_with(vec![
        track(1, 0, (0.0, 0.0), (0.0, 5.0)),
        track(1, 3, (0.0, 5.0), (10.0, 5.0)),
        track(1, 0, (10.0, 5.0), (10.0, 0.0)),
    ]);
    board.vias = vec![via(1, (0, 3), (0.0, 5.0)), via(1, (0, 3), (10.0, 5.0))].into();
    let new = lay(&board, (0.0, 0.0), &[(10.0, 0.0)], true);
    assert_eq!((new.tracks.len(), new.vias.len()), (1, 0));
}

#[test]
fn an_old_way_that_leads_elsewhere_or_is_locked_stays() {
    let mut branched = old_way();
    branched.push(track(1, 0, (5.0, 5.0), (5.0, 9.0)));
    assert_eq!(
        lay(&two_pads_with(branched), (0.0, 0.0), &[(10.0, 0.0)], true)
            .tracks
            .len(),
        5
    );
    let mut locked = old_way();
    locked[1].locked = true;
    assert_eq!(
        lay(&two_pads_with(locked), (0.0, 0.0), &[(10.0, 0.0)], true)
            .tracks
            .len(),
        4
    );
}

#[test]
fn only_the_part_between_the_joints_goes_when_a_track_is_joined_in_its_middle() {
    // A detour that starts and ends in the middle of two old tracks.
    let board = two_pads_with(old_way());
    let new = lay(&board, (0.0, 3.0), &[(10.0, 3.0)], true);
    let joined = Connectivity::new(&new);
    assert_eq!(joined.missing_on(NetId(1)), 0);
    let mut lengths: Vec<f64> = new.tracks.iter().map(|t| ends(t).0.distance(ends(t).1)).collect();
    lengths.sort_by(f64::total_cmp);
    assert_eq!(lengths, [3e6, 3e6, 10e6]);
}

#[test]
fn a_better_way_along_the_same_track_replaces_its_detour() {
    let detour = vec![
        track(1, 0, (0.0, 0.0), (3.0, 0.0)),
        track(1, 0, (3.0, 0.0), (5.0, 2.0)),
        track(1, 0, (5.0, 2.0), (7.0, 0.0)),
        track(1, 0, (7.0, 0.0), (10.0, 0.0)),
    ];
    let board = two_pads_with(detour);
    let new = lay(&board, (3.0, 0.0), &[(7.0, 0.0)], true);
    assert_eq!(new.tracks.len(), 3);
    assert_eq!(Connectivity::new(&new).missing_on(NetId(1)), 0);
}

fn finished(board: &Board, from: At) -> (Route, Result<(), Unfinished>) {
    let mut route = start(board, from);
    let done = route.finish(&Connectivity::new(board), &Arc::new(AtomicBool::new(false)));
    (route, done)
}

#[test]
fn it_finishes_at_the_nearest_thing_that_is_not_joined_yet() {
    let mut board = with_pads(vec![
        pad(1, (0.0, 0.0)),
        pad(1, (2.0, 0.0)),
        pad(1, (0.0, 7.0)),
        pad(1, (9.0, 0.0)),
    ]);
    board.tracks = vec![track(1, 0, (0.0, 0.0), (2.0, 0.0))].into();
    let (route, done) = finished(&board, (0.0, 0.0));
    assert_eq!(done, Ok(()));
    assert_eq!(route.preview().end, at((0.0, 7.0)));
    let new = route.command().unwrap().on(&board).unwrap().board;
    assert_eq!(Connectivity::new(&new).missing_on(NetId(1)), 1);
}

#[test]
fn it_finishes_through_a_via_where_the_goal_is_on_another_layer() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0))]);
    let far = Pad {
        layers: on(&[3]),
        ..pad(1, (10.0, 3.0))
    };
    Arc::make_mut(&mut board.footprints).push(Arc::new(part((0.0, 0.0), vec![far])));
    let (route, done) = finished(&board, (0.0, 0.0));
    assert_eq!(done, Ok(()));
    let Some(Command::Route { add, .. }) = route.command() else {
        panic!()
    };
    assert_eq!(add.iter().filter(|new| matches!(new, New::Via(_))).count(), 1);
    let new = route.command().unwrap().on(&board).unwrap().board;
    assert_eq!(Connectivity::new(&new).missing_on(NetId(1)), 0);
}

#[test]
fn it_finishes_through_two_vias_where_a_wall_is_in_the_way() {
    let mut board = two_pads_with(vec![track(2, 0, (5.0, -500.0), (5.0, 500.0))]);
    let wall = |layer| track(2, layer, (5.0, -500.0), (5.0, 500.0));
    Arc::make_mut(&mut board.tracks).extend([wall(1), wall(2)]);
    let (route, done) = finished(&board, (0.0, 0.0));
    assert_eq!(done, Ok(()));
    let laid = route.preview().fixed;
    assert_eq!(laid.vias.len(), 2);
    assert!(laid.tracks.iter().any(|t| t.layer == BOTTOM));
    let new = route.command().unwrap().on(&board).unwrap().board;
    assert_eq!(Connectivity::new(&new).missing_on(NetId(1)), 0);
}

#[test]
fn it_needs_no_via_between_two_pads_that_are_on_every_layer() {
    let wide = |x| Pad {
        layers: on(&[0, 1, 2, 3]),
        kind: PadKind::Through,
        drill: Some((mm(0.5), mm(0.5))),
        ..pad(1, (x, 0.0))
    };
    let mut board = with_pads(vec![wide(0.0), wide(10.0)]);
    board.tracks = vec![track(2, 0, (5.0, -500.0), (5.0, 500.0))].into();
    let (route, done) = finished(&board, (0.0, 0.0));
    assert_eq!(done, Ok(()));
    let laid = route.preview().fixed;
    assert!(laid.vias.is_empty());
    assert_eq!((laid.tracks.len(), laid.tracks[0].layer), (1, BOTTOM));
}

#[test]
fn it_says_why_it_cannot_finish() {
    assert_eq!(finished(&board(), (0.0, 0.0)).1, Err(Unfinished::NoNet));
    let joined = two_pads_with(old_way());
    assert_eq!(finished(&joined, (0.0, 0.0)).1, Err(Unfinished::NothingLeft));
    let ring = [(8.0, -2.0), (12.0, -2.0), (12.0, 2.0), (8.0, 2.0), (8.0, -2.0)];
    let mut walled = two_pads_with(ring.windows(2).map(|w| track(2, 0, w[0], w[1])).collect());
    // No via fits inside either.
    walled.tracks = walled
        .tracks
        .iter()
        .flat_map(|t| {
            (0..4).map(|layer| Track {
                layer: LayerId(layer),
                ..*t
            })
        })
        .chain((1..4).flat_map(|layer| {
            [-1.0, 0.0, 1.0].map(|y| Track {
                width: mm(1.0),
                ..track(2, layer, (8.0, y), (12.0, y))
            })
        }))
        .collect::<Vec<_>>()
        .into();
    let (route, done) = finished(&walled, (0.0, 0.0));
    assert_eq!(done, Err(Unfinished::NoWay));
    assert!(route.command().is_none() && !route.is_done());
}

#[test]
fn what_goes_is_named_by_its_number_on_the_board() {
    let board = two_pads_with(old_way());
    let mut route = start(&board, (0.0, 0.0));
    route.move_to(at((10.0, 0.0)));
    route.fix();
    let Some(Command::Route { remove, .. }) = route.command() else {
        panic!()
    };
    assert_eq!(remove, [0, 1, 2].map(Item::Track));
}
