//! Breaking tracks, rounding their corners, and giving arcs another radius.

mod common;

use common::sketch::{At, at, pad, track, via};
use common::*;
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::*;

fn options(mode: Mode) -> DragOptions {
    DragOptions {
        layer: TOP,
        mode,
        reach: 0,
    }
}

/// Level, slanted, then upright.
fn bent() -> Board {
    let places = [(0.0, 0.0), (10.0, 0.0), (14.0, 4.0), (14.0, 12.0)];
    with_tracks(places.windows(2).map(|w| track(1, 0, w[0], w[1])).collect())
}

fn all(board: &Board) -> Vec<u32> {
    (0..board.tracks.len() as u32).collect()
}

fn after(board: &Board, command: Option<ecad_edit::Command>) -> Board {
    command.unwrap().on(board).unwrap().board
}

/// How many sharp corners there are between tracks.
fn corners(board: &Board, tracks: &[u32]) -> usize {
    let reshaped = round_corners(&world(board), tracks, None);
    reshaped.done + reshaped.without_room
}

fn rounded(board: &Board) -> Board {
    after(board, round_corners(&world(board), &all(board), None).command)
}

fn arcs(board: &Board) -> Vec<u32> {
    let is_arc = |n: &u32| radius_of(&board.tracks[*n as usize]).is_some();
    all(board).into_iter().filter(is_arc).collect()
}

/// Every arc goes on from the straight tracks at its ends without a corner.
fn is_smooth(board: &Board) -> bool {
    arcs(board).iter().all(|&n| {
        let TrackShape::Arc(arc) = board.tracks[n as usize].shape else {
            return false;
        };
        let sweep = arc.sweep().unwrap();
        [arc.start, arc.end].iter().all(|&p| {
            let out = (p.x as f64 - sweep.cx, p.y as f64 - sweep.cy);
            let mut lines = board.tracks.iter().filter(|t| radius_of(t).is_none());
            let line = lines.find(|t| ends(t).0 == p || ends(t).1 == p);
            line.is_none_or(|line| {
                let d = ends(line).1 - ends(line).0;
                let (x, y) = (d.x as f64, d.y as f64);
                ((x * out.0 + y * out.1) / (x.hypot(y) * sweep.radius)).abs() < 1e-3
            })
        })
    })
}

#[test]
fn corners_between_tracks_become_arcs_that_run_on_smoothly() {
    let board = bent();
    assert_eq!(corners(&board, &all(&board)), 2);
    let now = rounded(&board);
    assert_eq!((arcs(&now).len(), now.tracks.len()), (2, 5));
    assert!(is_smooth(&now), "{:?}", now.tracks);
    assert_eq!(Connectivity::new(&now).missing(), Connectivity::new(&board).missing());
    // Only the corner between those that are chosen.
    assert_eq!(corners(&board, &[0, 1]), 1);
    assert_eq!(corners(&board, &[0, 2]), 0);
}

#[test]
fn a_corner_with_a_via_a_branch_or_a_locked_track_stays_sharp() {
    let mut board = bent();
    board.vias = vec![via(1, (0, 3), (10.0, 0.0))].into();
    assert_eq!(corners(&board, &all(&board)), 1);
    let mut board = bent();
    board.tracks = [&board.tracks[..], &[track(1, 0, (10.0, 0.0), (10.0, -5.0))]]
        .concat()
        .into();
    assert_eq!(corners(&board, &all(&board)), 1);
    let mut board = bent();
    let mut tracks = board.tracks.to_vec();
    tracks[0].locked = true;
    board.tracks = tracks.into();
    assert_eq!(corners(&board, &all(&board)), 1);
}

#[test]
fn an_arc_gets_the_radius_that_is_asked_for_where_it_fits() {
    let board = rounded(&bent());
    let set = |radius| round_corners(&world(&board), &arcs(&board), Some(mm(radius)));
    for radius in [0.5, 2.0, 5.0] {
        let now = after(&board, set(radius).command);
        for n in arcs(&now) {
            let is = radius_of(&now.tracks[n as usize]).unwrap();
            assert!((is - mm(radius)).abs() < 100, "{is} for {radius}");
        }
        assert!(is_smooth(&now), "{:?}", now.tracks);
    }
    // Two arcs of this radius need more than there is between their corners, so only one of them gets it.
    let reshaped = set(8.0);
    assert_eq!((reshaped.done, reshaped.without_room), (1, 1));
    // Without a radius the corners are sharp again.
    let sharp = after(&board, set(0.0).command);
    let mut was: Vec<_> = bent().tracks.iter().map(ends).collect();
    let mut is: Vec<_> = sharp.tracks.iter().map(ends).collect();
    let sorted = |list: &mut Vec<(Point, Point)>| {
        list.iter_mut().for_each(|(a, b)| {
            if (b.x, b.y) < (a.x, a.y) {
                std::mem::swap(a, b);
            }
        });
        list.sort_by_key(|(a, b)| (a.x, a.y, b.x, b.y));
    };
    sorted(&mut was);
    sorted(&mut is);
    assert_eq!(is, was);
}

#[test]
fn an_arc_keeps_clear_of_what_is_inside_its_corner() {
    let square = vec![
        track(1, 0, (0.0, 0.0), (10.0, 0.0)),
        track(1, 0, (10.0, 0.0), (10.0, 10.0)),
    ];
    let mut board = with_pads(vec![pad(2, (9.0, 1.0))]);
    board.tracks = square.into();
    let reshaped = round_corners(&world(&board), &all(&board), None);
    let now = after(&board, reshaped.command);
    let radius = radius_of(&now.tracks[arcs(&now)[0] as usize]).unwrap();
    assert!(radius < mm(1.5), "{radius}");
    assert_eq!(round_corners(&world(&now), &arcs(&now), Some(mm(3.0))).without_room, 1);

    let TrackShape::Arc(arc) = now.tracks[arcs(&now)[0] as usize].shape else {
        panic!()
    };
    let mut drag = Drag::start(world(&now), arc.mid, options(Mode::WalkAround)).unwrap();
    let stopped = drag.move_to(at((8.9, 1.1)));
    assert!(!stopped.arrives && !stopped.laid.tracks.is_empty());
    let mut through = Drag::start(world(&now), arc.mid, options(Mode::Mark)).unwrap();
    assert!(through.move_to(at((8.9, 1.1))).arrives);
}

#[test]
fn an_arc_that_is_dragged_follows_the_pointer_and_stays_smooth() {
    let board = rounded(&with_tracks(vec![
        track(1, 0, (0.0, 0.0), (10.0, 0.0)),
        track(1, 0, (10.0, 0.0), (10.0, 10.0)),
    ]));
    let TrackShape::Arc(arc) = board.tracks[arcs(&board)[0] as usize].shape else {
        panic!()
    };
    let mut drag = Drag::start(world(&board), arc.mid, options(Mode::WalkAround)).unwrap();
    assert!(drag.command().is_none());
    let to = |drag: &mut Drag, place: At| {
        assert!(drag.move_to(at(place)).arrives);
        let now = after(&board, drag.command());
        let TrackShape::Arc(arc) = now.tracks[arcs(&now)[0] as usize].shape else {
            panic!()
        };
        assert!(is_smooth(&now));
        arc.mid
    };
    assert!(to(&mut drag, (8.0, 2.0)).distance(at((8.0, 2.0))) < 100.0);
    assert!(to(&mut drag, (9.5, 0.5)).distance(at((9.5, 0.5))) < 100.0);
    // It goes as far as the shorter of the two tracks, and to a sharp corner at the other end.
    drag.move_to(at((0.0, 10.0)));
    let now = after(&board, drag.command());
    assert_eq!((now.tracks.len(), arcs(&now).len()), (1, 1));
    drag.move_to(at((12.0, -2.0)));
    let now = after(&board, drag.command());
    assert_eq!((now.tracks.len(), arcs(&now).len()), (2, 0));
    // Back where it was taken, nothing has changed.
    drag.move_to(arc.mid);
    assert!(drag.command().is_none());
}

#[test]
fn a_broken_track_has_a_corner_that_follows_the_pointer() {
    let board = with_tracks(vec![track(1, 0, (0.0, 0.0), (10.0, 0.0))]);
    let mut drag = Drag::broken(world(&board), at((4.0, 0.0)), options(Mode::WalkAround)).unwrap();
    // Two tracks in a line when it is left where it is.
    let halves = after(&board, drag.command());
    let halves: Vec<_> = halves.tracks.iter().map(ends).collect();
    assert_eq!(
        halves,
        [(at((0.0, 0.0)), at((4.0, 0.0))), (at((4.0, 0.0)), at((10.0, 0.0)))]
    );

    // The same at another place on the track.
    drag.move_to(at((6.0, 0.0)));
    let halves = after(&board, drag.command());
    let halves: Vec<_> = halves.tracks.iter().map(ends).collect();
    assert_eq!(
        halves,
        [(at((0.0, 0.0)), at((6.0, 0.0))), (at((6.0, 0.0)), at((10.0, 0.0)))]
    );

    assert!(drag.move_to(at((4.0, 2.0))).arrives);
    let now = after(&board, drag.command());
    assert!(now.tracks.len() >= 3);
    let through: Vec<Point> = now.tracks.iter().flat_map(|t| [ends(t).0, ends(t).1]).collect();
    assert!(
        [(0.0, 0.0), (4.0, 2.0), (10.0, 0.0)]
            .iter()
            .all(|&p| through.contains(&at(p))),
        "{through:?}"
    );
    assert_eq!(
        Drag::broken(world(&board), at((4.0, 5.0)), options(Mode::Stop)).err(),
        Some(NoDrag::Nothing)
    );
}
