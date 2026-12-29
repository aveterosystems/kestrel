//! Tracks beside the areas of other nets.

use std::sync::Arc;

use ecad_model::*;
use ecad_route::{Many, ManyOptions};

use crate::common::sketch::{self, at};
use crate::common::{self, TOP, ends};
use crate::{after, faults, few, routed, with_fills};

/// Two pads of the second net at the sides of the board, and an area of the first between them from `-high` to `high`,
/// routed on the layer of the area.
fn past_an_area(high: f64) -> (Board, Many) {
    let mut board = common::with_edge();
    let pads = vec![sketch::pad(2, (-4.0, 0.0)), sketch::pad(2, (4.0, 0.0))];
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
    let corners = [(-1.5, -high), (1.5, -high), (1.5, high), (-1.5, high)];
    let area = Zone {
        outline: vec![corners.map(at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.2),
        pour: Pour {
            islands: Islands::Keep,
            ..Pour::default()
        },
        ..sketch::zone(1, TOP.0, &[])
    };
    board.zones = Arc::new(vec![Arc::new(area)]);
    let board = with_fills(board);
    assert!(!board.zones[0].fills.is_empty());
    let options = ManyOptions {
        layers: vec![TOP],
        ..few()
    };
    let many = routed(&board, &options);
    (board, many)
}

/// Whether some of it lies in the middle of the area.
fn is_through(many: &Many, high: f64) -> bool {
    let inside = |place: Point| place.y.abs() < mm(high) && place.x.abs() < mm(1.5);
    let points = |track: &Track| {
        let (a, b) = ends(track);
        (0..=20).map(move |n| Point::new(a.x + (b.x - a.x) * n / 20, a.y + (b.y - a.y) * n / 20))
    };
    many.laid.tracks.iter().flat_map(points).any(inside)
}

#[test]
fn a_track_goes_round_the_area_of_another_net() {
    let (board, many) = past_an_area(3.0);
    assert!(many.open.is_empty());
    assert!(!is_through(&many, 3.0));
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn a_track_goes_through_the_area_of_another_net_when_there_is_no_way_round() {
    let (_, many) = past_an_area(4.8);
    assert!(many.open.is_empty());
    assert!(is_through(&many, 4.0));
}

/// Four layers with ground over the whole of the top and another, three ground pads and two of the second net on top.
fn with_ground_on(other: u8, others: [(f64, f64); 2]) -> Board {
    let mut board = common::with_edge();
    Arc::make_mut(&mut board.nets)[1].name = "GND".into();
    let grounds = [(-3.0, 3.0), (3.0, 3.0), (0.0, -3.0)].map(|place| sketch::pad(1, place));
    let others = others.map(|place| sketch::pad(2, place));
    let pads = grounds.into_iter().chain(others).collect();
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
    let corners = [(-4.9, -4.9), (4.9, -4.9), (4.9, 4.9), (-4.9, 4.9)];
    let area = |layer| Zone {
        outline: vec![corners.map(at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.2),
        join: PadJoin::Solid,
        ..sketch::zone(1, layer, &[])
    };
    board.zones = Arc::new([0, other].map(|layer| Arc::new(area(layer))).to_vec());
    with_fills(board)
}

fn ground_vias(many: &Many) -> usize {
    many.laid.vias.iter().filter(|via| via.net == NetId(1)).count()
}

#[test]
fn each_ground_pad_goes_down_before_tracks_cut_the_area_that_joins_it() {
    let (inner, bottom) = (1, 3);
    for layer in [inner, bottom] {
        let board = with_ground_on(layer, [(-4.0, 0.0), (4.0, 0.0)]);
        let many = routed(&board, &few());
        assert_eq!((many.open.len(), ground_vias(&many)), (0, 3));
        assert_eq!(faults(&after(&board, &many)), []);
    }
}

#[test]
fn ground_pads_stay_as_they_are_where_most_is_routed() {
    let mut board = with_ground_on(1, [(-1.0, 0.0), (1.0, 0.0)]);
    board.tracks = Arc::new(vec![
        sketch::track(3, 3, (-4.0, 4.0), (4.0, 4.0)),
        sketch::track(4, 3, (-4.0, -4.0), (4.0, -4.0)),
    ]);
    let many = routed(&board, &few());
    assert_eq!((many.open.len(), ground_vias(&many)), (0, 0));
}

#[test]
fn a_track_through_a_gap_leaves_ground_a_way_beside_it() {
    let gap = 0.45;
    let mut board = with_ground_on(3, [(0.0, 4.0), (2.0, -3.0)]);
    let wall = |a: (f64, f64), b: (f64, f64)| {
        Arc::new(Zone {
            keepout: Some(Keepout {
                tracks: true,
                vias: true,
                copper: true,
                ..Keepout::default()
            }),
            outline: vec![[a, (b.0, a.1), b, (a.0, b.1)].map(at).to_vec()],
            ..sketch::zone(0, 0, &[])
        })
    };
    let zones = Arc::make_mut(&mut board.zones);
    zones.truncate(1);
    zones.extend([wall((-5.0, -0.5), (-gap, 0.5)), wall((gap, -0.5), (5.0, 0.5))]);
    let board = with_fills(board);
    let only_top = ManyOptions {
        layers: vec![LayerId(0)],
        ..few()
    };
    let many = routed(&board, &only_top);
    assert!(many.open.is_empty(), "{:?}", many.open);
    assert_eq!(faults(&after(&board, &many)), []);
}
