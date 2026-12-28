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
