//! Lines that pass their protection before they go on.

use std::sync::Arc;

use ecad_model::*;
use ecad_route::{ManyOptions, Passing};
use ecad_rules::ItemId;

use crate::common::sketch::{self, at};
use crate::common::{self, TOP};
use crate::{after, faults, few, routed};

/// The connector, the protector and what it protects.
const PADS: [sketch::At; 3] = [(-4.0, -3.0), (-2.0, 3.0), (4.0, -3.0)];

/// A connector on the left, what it leads to on the right, and the protector away from the straight way between them.
fn protected() -> Board {
    let mut board = common::with_edge();
    let part = |place| Arc::new(sketch::part((0.0, 0.0), vec![sketch::pad(1, place)]));
    board.footprints = Arc::new(PADS.map(part).to_vec());
    board
}

fn passing() -> ManyOptions {
    ManyOptions {
        passing: vec![Passing {
            net: NetId(1),
            from: vec![ItemId::Pad(0, 0)],
            through: vec![ItemId::Pad(1, 0)],
        }],
        ..few()
    }
}

/// Whether a track branches off outside the pads: one ends beside where another goes on, or three end.
fn branches(board: &Board) -> bool {
    let lines = board.tracks.iter().filter_map(|track| match track.shape {
        TrackShape::Line { start, end } => Some([start, end]),
        TrackShape::Arc(_) => None,
    });
    let is_close = |a: Point, b: Point| a.distance(b) < mm(0.15) as f64;
    // The cut of a corner is no branch.
    let lines: Vec<[Point; 2]> = lines.filter(|[a, b]| !is_close(*a, *b)).collect();
    let is_outside = |end: &&Point| PADS.map(at).iter().all(|pad| pad.distance(**end) > mm(0.5) as f64);
    lines.iter().flatten().filter(is_outside).any(|&end| {
        let ends_too = |[a, b]: &&[Point; 2]| is_close(*a, end) || is_close(*b, end);
        let goes_on = |[a, b]: &[Point; 2]| {
            let detour = a.distance(end) + end.distance(*b) - a.distance(*b);
            detour < mm(0.01) as f64 && !is_close(*a, end) && !is_close(*b, end)
        };
        lines.iter().filter(ends_too).count() > 2 || lines.iter().any(goes_on)
    })
}

#[test]
fn a_line_passes_its_protector_before_it_goes_on() {
    let board = protected();
    assert!(
        branches(&after(&board, &routed(&board, &few()))),
        "or this shows nothing"
    );
    let many = routed(&board, &passing());
    assert_eq!((many.wanted, many.open.len()), (2, 0));
    let done = after(&board, &many);
    assert!(!branches(&done));
    assert_eq!(faults(&done), []);
}

#[test]
fn a_line_that_goes_on_already_is_joined_at_the_protector() {
    let mut board = protected();
    let [_, protector, chip] = PADS;
    // It comes closer to the connector than the protector is.
    let corner = (-2.0, -2.0);
    let track = |start, end| sketch::track(1, TOP.0, start, end);
    board.tracks = Arc::new(vec![track(protector, corner), track(corner, chip)]);
    assert!(
        branches(&after(&board, &routed(&board, &few()))),
        "or this shows nothing"
    );
    let done = after(&board, &routed(&board, &passing()));
    assert!(!branches(&done));
    assert_eq!(faults(&done), []);
}

#[test]
fn a_line_with_no_way_past_its_protector_is_joined_all_the_same() {
    let mut board = protected();
    // Walls leave the protector one way in, too narrow for a second track.
    let wall = |start, end| sketch::track(2, TOP.0, start, end);
    board.tracks = Arc::new(vec![
        wall((-2.9, 4.4), (-2.9, 2.0)),
        wall((-1.1, 4.4), (-1.1, 2.0)),
        wall((-2.9, 2.0), (-2.45, 2.0)),
        wall((-1.1, 2.0), (-1.55, 2.0)),
    ]);
    let options = ManyOptions {
        nets: vec![NetId(1)],
        layers: vec![TOP],
        ..passing()
    };
    let many = routed(&board, &options);
    assert_eq!((many.wanted, many.open.len()), (2, 0));
    assert!(branches(&after(&board, &many)));
    // The way past it is looked for once, and not each time that the net is laid.
    let without = ManyOptions {
        passing: Vec::new(),
        ..options
    };
    let usual = routed(&board, &without).work;
    assert!(many.work < 3 * usual, "{} and {usual} without", many.work);
}
