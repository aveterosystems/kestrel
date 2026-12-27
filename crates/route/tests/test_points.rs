//! Placing a test point: the net it takes, where it lands, and the room it needs.

mod common;

use std::sync::Arc;

use common::sketch::{at, pad, track, via, zone};
use common::*;
use ecad_edit::TestPoint;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::ItemId;

const PAD: TestPoint = TestPoint { size: MM, hole: None };
const THROUGH: TestPoint = TestPoint {
    size: 3 * MM / 2,
    hole: Some(7 * MM / 10),
};

fn options(point: TestPoint, side: Side, mode: Mode) -> TestPointOptions {
    TestPointOptions {
        point,
        net: None,
        side,
        mode,
        reach: 0,
    }
}

#[test]
fn it_takes_the_net_of_the_copper_on_its_side() {
    let board = with_tracks(vec![
        track(1, 0, (0.0, 0.0), (10.0, 0.0)),
        track(2, 3, (0.0, 5.0), (10.0, 5.0)),
    ]);
    let place = |to, point, side| place_test_point(&world(&board), at(to), &options(point, side, Mode::Stop));
    let top = place((5.0, 0.05), PAD, Side::Top).unwrap();
    assert_eq!(
        (top.net, top.at, top.on),
        (NetId(1), at((5.0, 0.0)), Some(ItemId::Track(0)))
    );
    let new = top.command(&board).unwrap().on(&board).unwrap().board;
    let part = &new.footprints[0];
    assert_eq!(
        (part.reference(), part.side, part.pads[0].net),
        ("TP1", Side::Top, NetId(1))
    );
    // The track on the other side is out of reach of a pad, and not of a hole.
    assert_eq!(place((5.0, 5.0), PAD, Side::Top), Err(NoTestPoint::NoNet));
    let below = place((5.0, 5.0), PAD, Side::Bottom).unwrap();
    let part = below.command(&board).unwrap().on(&board).unwrap().board.footprints[0].clone();
    assert_eq!(
        (below.net, part.side, part.place.at),
        (NetId(2), Side::Bottom, at((5.0, 5.0)))
    );
    assert!(part.pads[0].layers.contains(LayerId(3)) && !part.pads[0].layers.contains(LayerId(0)));
    assert_eq!(place((5.0, 5.0), THROUGH, Side::Top).unwrap().net, NetId(2));
}

#[test]
fn off_copper_it_needs_a_net_and_in_an_area_it_has_one() {
    let mut board = board();
    board.zones = vec![Arc::new(zone(3, 0, &[((0.0, 0.0), (9.0, 9.0))]))].into();
    let place = |to, net| {
        let options = TestPointOptions {
            net,
            ..options(PAD, Side::Top, Mode::Stop)
        };
        place_test_point(&world(&board), at(to), &options)
    };
    assert_eq!(place((4.0, 4.0), None).unwrap().net, NetId(3));
    assert_eq!(place((20.0, 4.0), None), Err(NoTestPoint::NoNet));
    let placed = place((20.0, 4.0), Some(NetId(2))).unwrap();
    assert_eq!((placed.net, placed.on), (NetId(2), None));
}

#[test]
fn it_keeps_its_distance_as_copper_as_wide_does() {
    // Copper of net 2 whose edge is 0.5 mm from the middle of a pad 1 mm wide at 0, 0.
    let mut board = with_pads(vec![pad(1, (0.0, 0.0))]);
    board.vias = vec![via(1, (0, 3), (0.0, 8.0))].into();
    let place = |to, point, mode| {
        let options = TestPointOptions {
            net: Some(NetId(2)),
            ..options(point, Side::Top, mode)
        };
        place_test_point(&world(&board), at(to), &options)
    };
    let edge = 0.5;
    let least = edge + 0.2 + 0.5;
    assert!(place((least + 0.001, 0.0), PAD, Mode::Stop).is_ok());
    let Err(NoTestPoint::NoRoom(Some(clash))) = place((least - 0.1, 0.0), PAD, Mode::Stop) else {
        panic!()
    };
    assert_eq!((clash.found, clash.wanted), (mm(0.1), mm(0.2)));
    let moved = place((least - 0.1, 0.0), PAD, Mode::WalkAround).unwrap();
    assert!((moved.at.x - mm(least)).abs() < 20_000, "{:?}", moved.at);
    let marked = place((least - 0.1, 0.0), PAD, Mode::Mark).unwrap();
    assert_eq!((marked.at, marked.clashes), (at((least - 0.1, 0.0)), vec![clash]));
    // One with a hole is in the way on every layer: half the via, the clearance and half the pad.
    assert!(place((0.0, 8.0 - 1.26), THROUGH, Mode::Stop).is_ok());
    assert!(place((0.0, 8.0 - 1.24), THROUGH, Mode::Stop).is_err());
}

#[test]
fn it_covers_no_pad_and_stays_on_the_board() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0))]);
    board.tracks = vec![track(1, 0, (0.0, 0.0), (4.0, 0.0))].into();
    let place = |to| place_test_point(&world(&board), at(to), &options(PAD, Side::Top, Mode::WalkAround));
    assert_eq!(place((0.0, 0.0)), Err(NoTestPoint::OverPad));
    assert_eq!(place((0.9, 0.0)), Err(NoTestPoint::OverPad));
    assert_eq!(place((2.0, 0.0)).unwrap().at, at((2.0, 0.0)));
    let outside = TestPointOptions {
        net: Some(NetId(1)),
        ..options(PAD, Side::Top, Mode::Mark)
    };
    let refused = place_test_point(&world(&with_edge()), at((9.0, 0.0)), &outside).unwrap_err();
    assert_eq!(refused.to_string(), "Outside the board.");
}
