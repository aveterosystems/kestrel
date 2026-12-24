//! What the head does about things in its way, in each mode.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, line, pad, track, via, zone};
use common::*;
use ecad_model::*;
use ecad_route::*;

fn in_mode(mode: Mode) -> Options {
    Options {
        mode,
        ..Options::on(TOP)
    }
}

/// A wall of another net across the way from the left to the right.
fn wall() -> Board {
    with_tracks(vec![track(1, 0, (5.0, -2.0), (5.0, 3.0))])
}

#[test]
fn marking_goes_through_and_says_what_is_too_close() {
    let mut route = start_with(&wall(), (0.0, 0.0), in_mode(Mode::Mark));
    let preview = route.move_to(at((10.0, 0.0)));
    assert_eq!(through(&preview.head.tracks), places(&[(0.0, 0.0), (10.0, 0.0)]));
    let [clash] = &preview.clashes[..] else {
        panic!("{:?}", preview.clashes)
    };
    assert_eq!(
        (clash.item, clash.kind),
        (Some(ecad_rules::ItemId::Track(0)), ClashKind::Copper)
    );
    assert_eq!((clash.at, clash.found, clash.wanted), (at((5.0, 0.0)), 0, mm(0.2)));
    // Beside it, the distance is told exactly.
    let mut route = start_with(&wall(), (0.0, 0.0), in_mode(Mode::Mark));
    let clash = route.move_to(at((4.65, 0.0))).clashes[0];
    assert_eq!((clash.found, clash.wanted), (mm(0.15), mm(0.2)));
}

#[test]
fn stopping_goes_as_far_as_the_rules_allow() {
    let mut route = start_with(&wall(), (0.0, 0.0), in_mode(Mode::Stop));
    let preview = route.move_to(at((10.0, 0.0)));
    assert!(!preview.arrives);
    let [start, end] = through(&preview.head.tracks)[..] else {
        panic!("{:?}", preview.head)
    };
    assert_eq!(start, at((0.0, 0.0)));
    assert!((end.x - mm(4.6)).abs() <= 1 && end.y == 0, "{end:?}");
}

#[test]
fn walking_goes_round_the_near_side_at_the_distance_asked_for() {
    let mut route = start(&wall(), (0.0, 0.0));
    let preview = route.move_to(at((10.0, 0.0)));
    assert!(preview.arrives);
    let way = through(&preview.head.tracks);
    // The wall ends at -2 at the top, which is nearer than 3 at the bottom.
    assert!(way.iter().any(|p| p.y <= mm(-2.4)), "{way:?}");
    assert!(way.iter().all(|p| p.y <= 0));
    assert_eq!(way.len(), 4, "{way:?}");
    is_in_steps_of_45(&way);
}

#[test]
fn walking_keeps_to_the_side_the_pointer_has_taken() {
    let mut route = start(&wall(), (0.0, 0.0));
    for (x, y) in [(2.0, 1.5), (4.0, 4.0), (6.0, 4.0), (8.0, 2.0)] {
        route.move_to(at((x, y)));
    }
    let way = through(&route.move_to(at((10.0, 0.0))).head.tracks);
    assert!(way.iter().any(|p| p.y >= mm(3.4)), "{way:?}");
}

#[test]
fn walking_goes_between_two_things_only_when_both_leave_room() {
    let gate = |gap: f64| {
        with_tracks(vec![
            track(1, 0, (5.0, -20.0), (5.0, -gap)),
            track(1, 0, (5.0, gap), (5.0, 20.0)),
        ])
    };
    let mut route = start(&gate(0.4), (0.0, 0.0));
    assert_eq!(
        through(&route.move_to(at((10.0, 0.0))).head.tracks),
        places(&[(0.0, 0.0), (10.0, 0.0)])
    );
    let mut route = start(&gate(0.399), (0.0, 0.0));
    let way = through(&route.move_to(at((10.0, 0.0))).head.tracks);
    assert!(way.iter().any(|p| p.y.abs() >= mm(20.4)), "{way:?}");
}

#[test]
fn where_the_pointer_has_no_room_the_nearest_place_with_room_is_taken() {
    let mut route = start(&wall(), (0.0, 0.0));
    let preview = route.move_to(at((4.9, 0.0)));
    assert!(!preview.arrives);
    assert_eq!(preview.end, at((4.6, 0.0)));
}

#[test]
fn copper_of_its_own_net_is_not_in_the_way() {
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (0.0, 5.0)),
        track(1, 0, (5.0, -2.0), (5.0, 3.0)),
    ]);
    let mut route = start(&board, (0.0, 0.0));
    let way = through(&route.move_to(at((10.0, 0.0))).head.tracks);
    assert_eq!(way, places(&[(0.0, 0.0), (10.0, 0.0)]));
}

#[test]
fn filled_areas_of_other_nets_are_not_in_the_way_but_forbidden_areas_are() {
    let mut poured = zone(1, 0, &[((3.0, -3.0), (7.0, 3.0))]);
    let go = |zone: &Zone| {
        let board = Board {
            zones: Arc::new(vec![Arc::new(zone.clone())]),
            ..board()
        };
        let mut route = start(&board, (0.0, 0.0));
        through(&route.move_to(at((10.0, 0.0))).head.tracks)
    };
    assert_eq!(go(&poured).len(), 2);
    poured.outline = vec![[(3.0, -3.0), (7.0, -3.0), (7.0, 3.0), (3.0, 3.0)].map(at).to_vec()];
    poured.fills.clear();
    let mut keepout = Keepout::default();
    poured.keepout = Some(keepout);
    assert_eq!(go(&poured).len(), 2);
    keepout.tracks = true;
    poured.keepout = Some(keepout);
    let way = go(&poured);
    // The track may touch the area with its edge, and no more.
    assert!(way.iter().any(|p| p.y.abs() >= mm(3.1)), "{way:?}");
}

#[test]
fn holes_and_the_edge_are_kept_away_from() {
    let mut board = board();
    board.limits = Arc::new(Limits {
        edge_clearance: Some(mm(0.5)),
        hole_clearance: Some(mm(0.25)),
        ..Limits::default()
    });
    board.shapes = vec![line(EDGE, 0, (-5.0, 2.0), (50.0, 2.0))].into();
    let hole = Pad {
        kind: PadKind::Unplated,
        drill: Some((mm(1.0), mm(1.0))),
        layers: common::sketch::on(&[0, 1, 2, 3]),
        ..pad(0, (5.0, 0.0))
    };
    let part = common::sketch::part((0.0, 0.0), vec![hole]);
    board.footprints = vec![Arc::new(part)].into();
    let mut route = start(&board, (0.0, 0.0));
    let way = through(&route.move_to(at((10.0, 0.0))).head.tracks);
    // Half the hole, what it asks for and half the track.
    let apart = away(&way, at((5.0, 0.0)));
    assert!(apart >= 0.85e6 - 1.0, "{apart}");
    let end = route.move_to(at((10.0, 1.9))).end;
    // The edge is the middle of the line that is drawn for it.
    assert_eq!(end, at((10.0, 1.4)));
}

#[test]
fn a_via_of_another_net_is_passed_on_every_layer_it_has_copper_on() {
    let mut board = board();
    board.vias = vec![via(1, (0, 3), (5.0, 0.0))].into();
    for layer in 0..4 {
        let mut route = start_with(&board, (0.0, 0.1), Options::on(LayerId(layer)));
        let way = through(&route.move_to(at((10.0, 0.1))).head.tracks);
        let apart = away(&way, at((5.0, 0.0)));
        // Half the via, the clearance and half the track. There is room, so it stays further away.
        assert!(apart > 0.6e6, "{apart}");
        is_in_steps_of_45(&way);
    }
}

#[test]
fn a_pointer_far_off_the_board_or_back_at_the_start_does_no_harm() {
    let far: At = (2000.0, -2000.0);
    let mut route = start(&wall(), (0.0, 0.0));
    assert!(route.move_to(at(far)).arrives);
    assert!(
        !route
            .move_to(at((0.0, 0.0)))
            .head
            .tracks
            .iter()
            .any(|t| ends(t).0 == ends(t).1)
    );
}

fn is_in_steps_of_45(way: &[Point]) {
    for leg in way.windows(2) {
        let d = leg[1] - leg[0];
        assert!(d.x == 0 || d.y == 0 || d.x.abs() == d.y.abs(), "{way:?}");
    }
}

/// How near a way comes to a place.
fn away(way: &[Point], place: Point) -> f64 {
    let to_leg = |leg: &[Point]| {
        let core = |a: Point, b: Point| ecad_rules::shape::Core::Line(a, b);
        let outline = |core| ecad_rules::shape::Outline::new(vec![ecad_rules::shape::Part::new(core, 0.0)]);
        let near = outline(core(leg[0], leg[1])).nearest(&outline(ecad_rules::shape::Core::Point(place)), 1e9);
        near.unwrap().distance
    };
    way.windows(2).map(to_leg).fold(f64::INFINITY, f64::min)
}
