//! Routing several nets together: side by side at the gap of the rules, through corners and round what is in the way,
//! into the pads at the other end, and through a row of vias.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, pad, part, track};
use common::*;
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::*;

const NETS: u32 = 5;

/// A row of five pads of the nets 1 to 5 going up from each of two places, 1 mm apart, and `more` pads.
fn board_with(to: At, more: Vec<Pad>) -> Board {
    let row = |from: At| {
        (1..=NETS).map(move |net| Pad {
            size: (mm(0.5), mm(0.5)),
            ..pad(net, (from.0, from.1 + f64::from(net - 1)))
        })
    };
    let pads = row((0.0, 0.0)).chain(row(to)).chain(more).collect();
    let mut board = board();
    board.footprints = Arc::new(vec![Arc::new(part((0.0, 0.0), pads))]);
    board
}

fn options(mode: Mode) -> Options {
    Options {
        mode,
        reach: mm(0.2),
        ..Options::on(TOP)
    }
}

fn start(board: &Board, mode: Mode) -> BusRoute {
    let world = world(board);
    let area = Rect::around([at((-1.0, -1.0)), at((1.0, 5.0))]);
    let ends = bus_ends_in(&world, area, TOP);
    assert_eq!(ends.len(), NETS as usize);
    BusRoute::start(world, &ends, at((1.0, 2.0)), options(mode)).unwrap()
}

fn laid(board: &Board, route: &BusRoute) -> Board {
    route.command().expect("something laid").on(board).unwrap().board
}

fn are_joined(board: &Board) -> bool {
    let joined = Connectivity::new(board);
    (1..=NETS).all(|net| joined.missing_on(NetId(net)) == 0)
}

fn segment_gap(a: (Point, Point), b: (Point, Point)) -> f64 {
    let to_segment = |p: Point, (s, e): (Point, Point)| {
        let (dx, dy) = ((e.x - s.x) as f64, (e.y - s.y) as f64);
        let t = (((p.x - s.x) as f64 * dx + (p.y - s.y) as f64 * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
        (s.x as f64 + t * dx - p.x as f64).hypot(s.y as f64 + t * dy - p.y as f64)
    };
    [
        to_segment(a.0, b),
        to_segment(a.1, b),
        to_segment(b.0, a),
        to_segment(b.1, a),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// The least gap between copper of two nets, over all tracks and vias on one layer.
fn least_gap(board: &Board) -> f64 {
    let tracks = board.tracks.iter().map(|t| (t.net, Some(t.layer), ends(t), t.width));
    let vias = board.vias.iter().map(|v| (v.net, None, (v.at, v.at), v.size));
    let all: Vec<_> = tracks.chain(vias).collect();
    let mut least = f64::INFINITY;
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            let meet = a.1.is_none() || b.1.is_none() || a.1 == b.1;
            if a.0 != b.0 && meet {
                least = least.min(segment_gap(a.2, b.2) - (a.3 + b.3) as f64 / 2.0);
            }
        }
    }
    least
}

/// How far the tracks are apart where they go side by side, at `x`.
fn lanes_at(board: &Board, x: f64) -> Vec<f64> {
    let x = mm(x);
    let mut places: Vec<f64> = board
        .tracks
        .iter()
        .filter_map(|track| {
            let (a, b) = ends(track);
            (a.y == b.y && a.x.min(b.x) <= x && x <= a.x.max(b.x)).then_some(to_mm(a.y))
        })
        .collect();
    places.sort_by(f64::total_cmp);
    places.windows(2).map(|two| two[1] - two[0]).collect()
}

#[test]
fn all_tracks_go_side_by_side_from_their_pads_to_theirs() {
    let board = board_with((30.0, 6.0), vec![]);
    let mut route = start(&board, Mode::WalkAround);
    assert_eq!(route.nets(), [1, 2, 3, 4, 5].map(NetId));
    assert_eq!(route.gap(), mm(0.2));
    // The pointer is on one of the pads, and the others follow.
    let preview = route.move_to(at((30.0, 7.0)));
    assert!(preview.arrives);
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(are_joined(&after));
    assert!(least_gap(&after) >= 0.2e6 - 3.0, "{}", least_gap(&after));
    let lanes = lanes_at(&after, 8.0);
    assert!(
        lanes.len() == 4 && lanes.iter().all(|by| (by - 0.4).abs() < 1e-5),
        "{lanes:?}"
    );
}

#[test]
fn a_gap_that_is_asked_for_is_kept_and_never_less_than_the_rules_want() {
    let board = board_with((30.0, 6.0), vec![]);
    let mut route = start(&board, Mode::WalkAround);
    for (asked, kept) in [(Some(mm(0.5)), 0.7), (Some(mm(0.05)), 0.4), (None, 0.4)] {
        route.set_gap(asked);
        // The tracks are 0.2 mm wide.
        assert_eq!(route.gap(), mm(kept) - mm(0.2));
        route.move_to(at((30.0, 7.0)));
        let mut route_now = start(&board, Mode::WalkAround);
        route_now.set_gap(asked);
        route_now.move_to(at((30.0, 7.0)));
        assert_eq!(route_now.fix(), Fixed::Arrived);
        let lanes = lanes_at(&laid(&board, &route_now), 8.0);
        assert!(lanes.iter().all(|by| (by - kept).abs() < 1e-5), "{asked:?}: {lanes:?}");
    }
}

#[test]
fn they_go_round_what_is_in_the_way() {
    let block = Pad {
        shape: PadShape::Rect,
        size: (mm(3.0), mm(6.0)),
        ..pad(0, (15.0, 2.0))
    };
    let board = board_with((30.0, 0.0), vec![block]);
    let mut route = start(&board, Mode::WalkAround);
    route.move_to(at((30.0, 0.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(are_joined(&after));
    assert!(least_gap(&after) >= 0.2e6 - 3.0, "{}", least_gap(&after));
    for track in after.tracks.iter() {
        let (a, b) = ends(track);
        for n in 0..=20 {
            let share = f64::from(n) / 20.0;
            let on = |a: i64, b: i64| to_mm(a) + (to_mm(b) - to_mm(a)) * share;
            let (x, y) = (on(a.x, b.x), on(a.y, b.y));
            let away = (x - 15.0).abs() - 1.5;
            let away = (away.max(0.0)).hypot(((y - 2.0).abs() - 3.0).max(0.0));
            assert!(away >= 0.3 - 1e-5, "{away} at {x} {y}");
        }
    }
}

#[test]
fn tracks_go_straight_on_past_a_second_row_before_they_come_together() {
    // Between the pads of the row behind there is room for one track each, but not to come in to the others.
    let behind = (0..6).map(|n| pad(0, (2.0, f64::from(n) - 0.5)));
    let small = behind.map(|pad| Pad {
        size: (mm(0.4), mm(0.4)),
        ..pad
    });
    let board = board_with((30.0, 6.0), small.collect());
    let mut route = start(&board, Mode::WalkAround);
    route.move_to(at((30.0, 6.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(are_joined(&after));
    assert!(lanes_at(&after, 2.0).iter().all(|by| (by - 1.0).abs() < 1e-5));
    assert!(lanes_at(&after, 8.0).iter().all(|by| (by - 0.4).abs() < 1e-5));
}

#[test]
fn a_click_lays_as_much_as_there_is_room_for() {
    // A wall across the board, 10 mm from the pads.
    let wall = Pad {
        shape: PadShape::Rect,
        size: (mm(1.0), mm(400.0)),
        ..pad(0, (12.0, 0.0))
    };
    let board = board_with((30.0, 6.0), vec![wall]);
    let mut route = start(&board, Mode::Stop);
    assert!(!route.move_to(at((20.0, 2.0))).arrives);
    assert_eq!(route.fix(), Fixed::GoesOn);
    let after = laid(&board, &route);
    let farthest = after.tracks.iter().map(|track| ends(track).1.x).max().unwrap();
    assert!(farthest > mm(10.5) && farthest <= mm(11.2), "{farthest}");
}

#[test]
fn a_change_of_layer_puts_a_row_of_vias() {
    let board = board_with((30.0, 6.0), vec![]);
    let mut route = start(&board, Mode::WalkAround);
    route.move_to(at((10.0, 2.0)));
    route.change_layer(BOTTOM, Through::All);
    let preview = route.move_to(at((10.0, 2.0)));
    assert_eq!(preview.head.vias.len(), 5);
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), BOTTOM);
    route.move_to(at((20.0, 9.0)));
    route.change_layer(TOP, Through::All);
    route.move_to(at((20.0, 9.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    route.move_to(at((30.0, 8.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert_eq!(after.vias.len(), 10);
    assert!(are_joined(&after));
    assert!(least_gap(&after) >= 0.2e6 - 3.0, "{}", least_gap(&after));
    // Taking clicks back goes to the layer before, and in the end to nothing.
    while route.take_back() {}
    assert_eq!(route.layer(), TOP);
    assert!(route.command().is_none());
}

#[test]
fn every_place_of_the_pointer_keeps_the_rules() {
    let board = board_with((30.0, 6.0), vec![pad(0, (8.0, 7.0)), pad(0, (9.0, -3.0))]);
    let mut fixed = 0;
    for mode in [Mode::WalkAround, Mode::Stop, Mode::Push] {
        for x in [-12.0, -4.0, 0.0, 1.0, 3.0, 6.0, 12.0] {
            for y in [-9.0, -2.0, 0.0, 2.0, 5.0, 11.0] {
                let mut route = start(&board, mode);
                route.move_to(at((x, y)));
                if route.fix() == Fixed::Nothing {
                    continue;
                }
                route.move_to(at((x + 5.0, y + 6.0)));
                route.change_layer(BOTTOM, Through::All);
                route.fix();
                route.move_to(at((x, y + 12.0)));
                route.fix();
                let Some(_) = route.command() else { continue };
                let after = laid(&board, &route);
                assert!(
                    least_gap(&after) >= 0.2e6 - 3.5,
                    "{mode:?} ({x}, {y}): {}",
                    least_gap(&after)
                );
                fixed += 1;
            }
        }
    }
    assert!(fixed > 90, "{fixed} of 126");
}

#[test]
fn what_is_in_the_way_is_pushed_aside() {
    let mut board = board_with((30.0, 0.0), vec![]);
    let nets = Arc::make_mut(&mut board.nets);
    nets.push(nets[1].clone());
    nets[6].name = "other".into();
    board.tracks = Arc::new(vec![
        track(6, 0, (8.0, 8.0), (13.0, 3.0)),
        track(6, 0, (13.0, 3.0), (17.0, 3.0)),
        track(6, 0, (17.0, 3.0), (22.0, 8.0)),
    ]);
    let mut route = start(&board, Mode::Push);
    let preview = route.move_to(at((30.0, 0.0)));
    assert!(!preview.pushed.tracks.is_empty());
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(are_joined(&after));
    assert!(least_gap(&after) >= 0.2e6 - 3.0, "{}", least_gap(&after));
}

#[test]
fn what_cannot_go_together_is_refused_with_a_reason() {
    let board = board_with((30.0, 0.0), vec![pad(1, (5.0, 0.0))]);
    let world = world(&board);
    let end = |place: At| bus_end_at(&world, at(place), mm(0.1), TOP).unwrap();
    let start = |ends: &[BusEnd]| BusRoute::start(world.clone(), ends, at((2.0, 0.0)), options(Mode::Stop)).err();
    assert_eq!(start(&[end((0.0, 0.0))]), Some(NoBus::TooFew));
    assert_eq!(start(&[end((0.0, 0.0)), end((5.0, 0.0))]), Some(NoBus::SameNet));
    let square = [(0.0, 0.0), (0.0, 1.0), (30.0, 2.0), (30.0, 3.0)].map(end);
    assert_eq!(start(&square), None, "each in a place of its own");
    assert_eq!(bus_end_at(&world, at((12.0, 0.0)), mm(0.1), TOP), None);
    // The net with two pads in the box is left out.
    let both = bus_ends_in(&world, Rect::around([at((-1.0, -1.0)), at((6.0, 5.0))]), TOP);
    assert_eq!(both.iter().map(|end| end.net.0).collect::<Vec<_>>(), [2, 3, 4, 5]);
}
