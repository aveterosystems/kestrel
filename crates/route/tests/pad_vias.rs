//! Vias of their own for pads with an area on another layer, on small boards.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use common::*;
use ecad_model::*;
use ecad_route::pad_vias;

/// The 10 mm board with net 2 filled over the bottom, and one part.
fn board(pads: Vec<Pad>) -> Board {
    Board {
        zones: Arc::new(vec![Arc::new(sketch::zone(2, BOTTOM.0, &[((-4.5, -4.5), (4.5, 4.5))]))]),
        footprints: Arc::new(vec![Arc::new(sketch::part((0., 0.), pads))]),
        ..with_edge()
    }
}

fn rect(number: &str, net: u32, place: (f64, f64), size: (f64, f64)) -> Pad {
    Pad {
        number: number.into(),
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        ..sketch::pad(net, place)
    }
}

#[test]
fn a_capacitor_gets_one_via_beside_its_ground_pad_and_none_at_the_other() {
    let board = board(vec![
        rect("1", 1, (-0.5, 0.), (0.5, 0.6)),
        rect("2", 2, (0.5, 0.), (0.5, 0.6)),
    ]);
    let done = pad_vias(&world(&board), &[]);
    assert_eq!((done.given, done.under), (vec![(0, 1)], 0));
    let [via] = &done.laid.vias[..] else {
        panic!("{:?}", done.laid)
    };
    assert_eq!(via.net, NetId(2));
    // Its ring touches the pad at most, and its track leads into the pad.
    let gap = via.at.distance(at((0.5, 0.)));
    assert!((mm(0.55) as f64..mm(1.) as f64).contains(&gap), "{gap}");
    assert_eq!(done.laid.tracks.len(), 1);
    let on = Board {
        vias: Arc::new(vec![via.clone()]),
        ..board
    };
    assert_eq!(pad_vias(&world(&on), &[]).laid.vias, [], "it has its own now");
}

#[test]
fn a_via_in_the_area_that_joins_its_pad_solid_gets_no_track() {
    let joined = |join: PadJoin| {
        let mut board = board(vec![rect("1", 2, (0., 0.), (1., 1.))]);
        let top = Zone {
            join,
            outline: vec![[(-3., -3.), (3., -3.), (3., 3.), (-3., 3.)].map(at).to_vec()],
            spoke_gap: mm(0.2),
            spoke_width: mm(0.1),
            ..sketch::zone(2, TOP.0, &[])
        };
        let top = world(&board).filled(
            &Board {
                zones: Arc::new(vec![Arc::new(top)]),
                ..board.clone()
            },
            None,
        );
        let top = top.unwrap().board().zones[0].clone();
        Arc::make_mut(&mut board.zones).push(top);
        pad_vias(&world(&board), &[]).laid
    };
    let solid = joined(PadJoin::Solid);
    assert_eq!((solid.vias.len(), solid.tracks.len()), (1, 0));
    let spoked = joined(PadJoin::Spokes);
    assert_eq!(
        (spoked.vias.len(), spoked.tracks.len()),
        (1, 1),
        "the gap of its spokes lies between"
    );
}

#[test]
fn a_via_a_millimetre_away_is_its_own_and_one_further_isn_t() {
    let with = |x: f64| Board {
        vias: Arc::new(vec![sketch::via(2, (0, 3), (x, 0.))]),
        ..board(vec![rect("1", 2, (0., 0.), (1., 1.))])
    };
    assert!(pad_vias(&world(&with(1.75)), &[]).laid.vias.is_empty());
    assert_eq!(pad_vias(&world(&with(1.9)), &[]).laid.vias.len(), 1);
}

#[test]
fn a_turned_part_gets_its_vias_beside_and_in_its_pads() {
    // The angle of a pad is that on the board.
    let turned = |pads: Vec<Pad>| {
        let pads = pads.into_iter().map(|pad| Pad { angle: 90., ..pad }).collect();
        let mut board = board(pads);
        Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]).place.angle = 90.;
        board
    };
    let done = pad_vias(&world(&turned(vec![rect("1", 2, (0., 0.), (0.4, 3.))])), &[]);
    let at = done.laid.vias[0].at;
    assert!(
        at.y.abs() >= mm(0.5) && at.y.abs() < mm(0.6) && at.x.abs() < mm(1.5),
        "{at:?}"
    );
    let mut under = chip(1.);
    under[6].size = (mm(0.8), mm(2.8));
    let done = pad_vias(&world(&turned(under)), &[]);
    assert_eq!(done.laid.vias.len(), 3);
    assert!(done.laid.vias.iter().all(|via| via.at.y == 0));
}

/// A chip with a ring of small pads round a large one.
fn chip(size: f64) -> Vec<Pad> {
    let ring = [(-3., -1.), (-3., 1.), (3., -1.), (3., 1.), (0., -3.), (0., 3.)];
    let ring = ring
        .iter()
        .zip(1..)
        .map(|(&place, n)| rect(&n.to_string(), 1, place, (0.4, 0.4)));
    ring.chain([rect("7", 2, (0., 0.), (size, size))]).collect()
}

#[test]
fn the_pad_under_a_chip_gets_a_grid_that_fits_it() {
    // (2.9 - 0.6) / 1.0 leaves two steps of 1.15 mm.
    let board = board(chip(2.9));
    let done = pad_vias(&world(&board), &[]);
    assert_eq!((done.laid.vias.len(), done.under), (9, 9));
    assert!(done.laid.tracks.is_empty());
    for via in &done.laid.vias {
        assert!(via.at.x.abs() <= mm(1.15) && via.at.y.abs() <= mm(1.15), "{:?}", via.at);
    }
    // A track on the other side takes the middle row, and those beside it stay.
    let crossed = Board {
        tracks: Arc::new(vec![sketch::track(1, BOTTOM.0, (-4., 0.), (4., 0.))]),
        ..board
    };
    let done = pad_vias(&world(&crossed), &[]);
    assert_eq!((done.laid.vias.len(), done.no_room), (6, vec![]));
}

#[test]
fn a_small_pad_under_a_chip_gets_two_vias_where_they_fit_and_else_one() {
    let count = |size: (f64, f64)| {
        let mut pads = chip(1.);
        pads[6].size = (mm(size.0), mm(size.1));
        pad_vias(&world(&board(pads)), &[]).laid.vias.len()
    };
    // Vias of 0.6 mm. Two of them keep copper in between.
    assert_eq!(
        [(1.2, 0.8), (1.3, 0.8), (0.8, 1.3), (1.3, 1.3)].map(count),
        [1, 2, 2, 2]
    );
}

/// The same board with net 1 over an inner layer.
fn over_a_plane(pads: Vec<Pad>) -> Board {
    let plane = Zone {
        outline: vec![[(-4.5, -4.5), (4.5, -4.5), (4.5, 4.5), (-4.5, 4.5)].map(at).to_vec()],
        ..sketch::zone(1, 2, &[((-4.5, -4.5), (4.5, 4.5))])
    };
    let mut board = board(pads);
    Arc::make_mut(&mut board.zones).push(Arc::new(plane));
    board
}

#[test]
fn a_grid_that_is_there_in_part_is_made_whole_over_a_plane_of_another_net() {
    let mut board = over_a_plane(chip(2.9));
    let mut vias = pad_vias(&world(&board), &[NetId(2)]).laid.vias;
    assert_eq!(vias.len(), 9);
    vias.truncate(6);
    board.vias = Arc::new(vias);
    // The plane has holes round those six now.
    let filled = world(&board).filled(&board, None).unwrap();
    assert_eq!(pad_vias(&filled, &[NetId(2)]).laid.vias.len(), 3);
}

#[test]
fn a_hole_further_on_in_a_plane_leaves_a_grid_whole() {
    let mut board = over_a_plane(chip(2.9));
    for (x, y) in [(-3.9, 0.), (3.9, 0.), (3.9, 2.5)] {
        Arc::make_mut(&mut board.vias).push(sketch::via(2, (0, 3), (x, y)));
    }
    let filled = world(&board).filled(&board, None).unwrap();
    assert_eq!(pad_vias(&filled, &[NetId(2)]).laid.vias.len(), 9);
}

#[test]
fn a_pad_without_room_is_told_of_and_other_nets_are_left_alone() {
    let mut walled = board(chip(0.9));
    let wall = [((-4., 0.), (4., 0.)), ((0., -4.), (0., 4.))];
    walled.tracks = Arc::new(wall.map(|(from, to)| sketch::track(1, BOTTOM.0, from, to)).to_vec());
    let done = pad_vias(&world(&walled), &[]);
    assert_eq!((done.laid.vias.len(), done.no_room), (0, vec![(0, 6)]));
    assert_eq!(pad_vias(&world(&board(chip(2.9))), &[NetId(1)]), Default::default());
}
