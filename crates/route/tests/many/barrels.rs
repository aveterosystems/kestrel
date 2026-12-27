//! Pads on the top that a track joins to an area on the bottom, with as many vias as the track asks for.

use std::sync::Arc;

use ecad_model::*;
use ecad_route::FewVias;

use crate::common::sketch::{self, At, at};
use crate::common::{self, BOTTOM, TOP};
use crate::{after, faults, few, routed};

/// Two pads of net 1 on the top, and an area of it on the bottom. Its tracks are 1 mm wide, for
/// 2.4 A, and a via with a hole of 0.3 mm may carry 1.6 A.
fn board() -> Board {
    let mut board = common::with_edge();
    let corners = [(-5., -5.), (5., -5.), (5., 5.), (-5., 5.)];
    let area = Zone {
        outline: vec![corners.map(at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.25),
        spoke_gap: mm(0.3),
        spoke_width: mm(0.5),
        ..sketch::zone(1, BOTTOM.0, &[])
    };
    board.zones = Arc::new(vec![Arc::new(area)]);
    let pad = sketch::part(
        (0., 0.),
        [(0., 0.), (1.3, 0.)].map(|place| sketch::pad(1, place)).to_vec(),
    );
    board.footprints = Arc::new(vec![Arc::new(pad)]);
    let power = NetClass {
        name: "Power".into(),
        track_width: Some(mm(1.0)),
        via_size: Some(mm(0.6)),
        via_drill: Some(mm(0.3)),
        ..NetClass::default()
    };
    Arc::make_mut(&mut board.classes).push(power);
    Arc::make_mut(&mut board.nets)[1].class = 1;
    board
}

#[test]
fn a_wide_track_joins_its_area_through_as_many_vias_as_it_asks_for() {
    let board = board();
    let many = routed(&board, &few());
    assert_eq!((many.open.len(), many.laid.vias.len()), (0, 2));
    assert_eq!(many.few_vias, []);
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn a_place_without_room_for_them_is_told() {
    let mut board = board();
    // Pads through the board leave room for one via beside the second pad.
    let wall = |place: At, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        kind: PadKind::Through,
        drill: Some((mm(0.3), mm(0.3))),
        layers: sketch::on(&[TOP.0, BOTTOM.0]),
        ..sketch::pad(0, place)
    };
    let walls = vec![
        wall((1.2, 1.2), (4.8, 0.8)),
        wall((1.2, -1.2), (4.8, 0.8)),
        wall((2.6, 0.95), (1.2, 0.8)),
        wall((2.6, -0.95), (1.2, 0.8)),
        wall((-1.2, 0.0), (0.8, 3.2)),
        wall((3.3, 0.0), (0.8, 3.2)),
    ];
    Arc::make_mut(&mut board.footprints).push(Arc::new(sketch::part((0., 0.), walls)));
    let many = routed(&board, &few());
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
    let [FewVias { has, needs, .. }] = many.few_vias[..] else {
        panic!("{:?}", many.few_vias)
    };
    assert_eq!((has, needs), (1, 2));
}

/// The width of a pair is for its impedance.
#[test]
fn half_of_a_pair_gets_no_more_vias_and_no_necks() {
    let mut board = board();
    let class = &mut Arc::make_mut(&mut board.classes)[1];
    (class.pair_width, class.pair_gap) = (Some(mm(1.0)), Some(mm(0.3)));
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    let many = routed(&board, &few());
    assert_eq!((many.open.len(), many.laid.vias.len()), (0, 1));
    assert_eq!((many.few_vias, many.necks), (vec![], vec![]));
}
