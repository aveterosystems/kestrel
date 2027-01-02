//! Main supplies, on boards with the ground on an inner layer.

use std::sync::Arc;

use ecad_model::*;
use ecad_route::ManyOptions;

use crate::common::sketch::{self, At, at};
use crate::common::{self, BOTTOM, EDGE, TOP};
use crate::{after, faults, few, routed};

/// A board with net 2 as its ground, 40 mm by 24 mm and as much more at each corner as `tab` says. Net 1 has a pad near
/// two corners, and a row of them along the middle.
fn board(tab: f64) -> Board {
    let mut board = common::with_edge();
    let around = |x: f64, y: f64| [(-x, -y), (x, -y), (x, y), (-x, y), (-x, -y)];
    let (x, y, far) = (15., 12., 12. + tab);
    let quarter = [(-20., -far), (-x, -far), (-x, -y), (x, -y), (x, -far), (20., -far)];
    let half = quarter.into_iter().chain(quarter.map(|(x, y)| (-x, -y)));
    let edge: Vec<At> = half.chain([quarter[0]]).collect();
    let side = |ends: &[At]| sketch::line(EDGE, 0, ends[0], ends[1]);
    let sides = edge.windows(2).filter(|ends| ends[0] != ends[1]);
    board.shapes = sides.map(side).collect::<Vec<_>>().into();
    Arc::make_mut(&mut board.nets)[2].name = "GND".into();
    let ground = Zone {
        outline: vec![around(19., 11.)[..4].iter().copied().map(at).collect()],
        clearance: mm(0.2),
        min_width: mm(0.25),
        ..sketch::zone(2, 1, &[])
    };
    board.zones = Arc::new(vec![Arc::new(ground)]);
    let row = (-5..=5).map(|n| (3. * f64::from(n), 0.));
    let pads = row.chain([(-18., -8.), (18., 8.)]);
    let parts = pads.map(|place| Arc::new(sketch::part(place, vec![sketch::pad(1, (0., 0.))])));
    board.footprints = Arc::new(parts.collect());
    board
}

#[test]
fn a_main_supply_runs_broad_along_the_edge_and_leaves_the_middle_to_others() {
    runs_along_the_edge(&board(0.));
}

#[test]
fn the_edge_is_that_of_the_outline_and_not_of_a_box_round_it() {
    runs_along_the_edge(&board(8.));
}

fn runs_along_the_edge(board: &Board) {
    let along_edge = |trunks: Vec<NetId>, width: Nm| {
        let layers = vec![TOP, BOTTOM];
        let many = routed(
            board,
            &ManyOptions {
                trunks,
                layers,
                ..few()
            },
        );
        assert_eq!((many.open.len(), faults(&after(board, &many))), (0, vec![]));
        let is_along = |p: Point| p.x.abs() > mm(17.) || p.y.abs() > mm(9.);
        let ends = many.laid.tracks.iter().filter_map(|track| match track.shape {
            TrackShape::Line { start, end } if track.layer == BOTTOM && track.width >= width => Some([start, end]),
            _ => None,
        });
        let ends = ends.filter(|ends| ends.iter().all(|&end| is_along(end)));
        ends.map(|[from, to]| from.distance(to)).sum::<f64>()
    };
    let (main, other) = (along_edge(vec![NetId(1)], mm(0.4)), along_edge(Vec::new(), 0));
    assert!(main > 25e6 && other < 10e6, "{main} and {other} for any other net");
}
