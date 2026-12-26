//! Stitching areas and shielding tracks with vias, on small boards.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use common::*;
use ecad_edit::{History, Item};
use ecad_model::*;
use ecad_route::{NoStitch, ViaRows, shield_tracks, stitch_vias};

fn rows(net: Option<u32>, pitch: f64) -> ViaRows {
    ViaRows {
        net: net.map(NetId),
        pitch: mm(pitch),
        size: None,
    }
}

/// An area of a net filled on the top and the bottom.
fn area(net: u32, from: (f64, f64), to: (f64, f64)) -> Arc<Zone> {
    let mut zone = sketch::zone(net, 0, &[(from, to)]);
    let bottom = ZoneFill {
        layer: BOTTOM,
        ..zone.fills[0].clone()
    };
    zone.fills.push(bottom);
    zone.layers = sketch::on(&[0, 3]);
    Arc::new(zone)
}

/// The 10 mm board with an area of net 2 filled from -4 mm to 4 mm, and a track of net 1 across its middle.
fn board_with_area() -> Board {
    Board {
        zones: Arc::new(vec![area(2, (-4.0, -4.0), (4.0, 4.0))]),
        tracks: Arc::new(vec![sketch::track(1, 0, (-4.0, 0.0), (4.0, 0.0))]),
        ..with_edge()
    }
}

#[test]
fn an_area_gets_a_grid_of_its_own_net_kept_inside_and_clear_of_other_copper() {
    let board = board_with_area();
    let stitched = stitch_vias(&world(&board), Item::Zone(0), &rows(None, 1.0)).unwrap();
    // A whole via fits from -3 mm to 3 mm, and the row on the track is left out.
    assert_eq!(stitched.vias.len(), 7 * 6);
    for via in &stitched.vias {
        assert_eq!(via.net, NetId(2));
        assert!(
            via.at.x.abs() <= mm(3.0) && via.at.y.abs() <= mm(3.0) && via.at.y != 0,
            "{:?}",
            via.at
        );
    }
    let mut history = History::new(board.clone());
    history.apply(&stitched.command.unwrap()).unwrap();
    assert_eq!(history.labels().last(), Some("Stitch with vias"));
    assert_eq!(history.board().vias.len(), 42);
    history.undo();
    assert!(history.board().vias.is_empty());
}

#[test]
fn a_via_joined_on_one_layer_alone_is_left_out() {
    let mut board = board_with_area();
    Arc::make_mut(&mut board.zones)[0] = Arc::new(sketch::zone(2, 0, &[((-4.0, -4.0), (4.0, 4.0))]));
    let stitched = stitch_vias(&world(&board), Item::Zone(0), &rows(None, 1.0)).unwrap();
    assert!(stitched.vias.is_empty() && stitched.command.is_none());
}

#[test]
fn vias_keep_off_tracks_of_their_own_net() {
    let mut board = board_with_area();
    Arc::make_mut(&mut board.tracks)[0].net = NetId(2);
    let stitched = stitch_vias(&world(&board), Item::Zone(0), &rows(None, 1.0)).unwrap();
    assert_eq!(stitched.vias.len(), 7 * 6);
    assert!(stitched.vias.iter().all(|via| via.at.y != 0));
}

#[test]
fn vias_pierce_another_net_s_plane_only_where_it_stays_whole_round_them() {
    let plane = |half: f64| Arc::new(sketch::zone(4, 1, &[((-4.0, -half), (4.0, half))]));
    let mut board = board_with_area();
    Arc::make_mut(&mut board.zones).push(plane(4.0));
    assert_eq!(
        stitch_vias(&world(&board), Item::Zone(0), &rows(None, 1.0))
            .unwrap()
            .vias
            .len(),
        42
    );
    // In a strip 2.4 mm wide the rows 1 mm off its middle would leave 0.2 mm of it beside their holes.
    Arc::make_mut(&mut board.zones)[1] = plane(1.2);
    let stitched = stitch_vias(&world(&board), Item::Zone(0), &rows(None, 1.0)).unwrap();
    assert_eq!(stitched.vias.len(), 7 * 4);
    assert!(stitched.vias.iter().all(|via| via.at.y.abs() >= mm(2.0)));
}

#[test]
fn vias_closer_than_their_holes_allow_are_left_out() {
    let board = board_with_area();
    let stitched = stitch_vias(&world(&board), Item::Zone(0), &rows(None, 0.2)).unwrap();
    assert!(stitched.vias.len() > 10);
    for (n, a) in stitched.vias.iter().enumerate() {
        for b in &stitched.vias[n + 1..] {
            assert!(a.at.distance(b.at) >= mm(0.6) as f64, "{:?} {:?}", a.at, b.at);
        }
    }
}

#[test]
fn a_closed_shape_is_stitched_with_the_chosen_net_and_other_things_are_refused() {
    let rect = Shape {
        kind: ShapeKind::Rect {
            a: at((-2.0, -2.0)),
            b: at((2.0, 2.0)),
            radius: 0,
        },
        ..sketch::line(0, 0, (0.0, 0.0), (0.0, 0.0))
    };
    let mut board = Board {
        zones: Arc::new(vec![area(3, (-4.0, -4.0), (4.0, 4.0))]),
        ..with_edge()
    };
    Arc::make_mut(&mut board.shapes).extend([rect, sketch::line(0, 0, (-4.0, 4.0), (4.0, 4.0))]);
    let shape = Item::Shape(4);
    let world = world(&board);
    assert_eq!(
        stitch_vias(&world, shape, &rows(None, 1.0)).unwrap_err(),
        NoStitch::NoNet
    );
    // From -1.5 mm to 1.5 mm a whole via fits, so the grid of 1 mm keeps -1, 0 and 1 each way.
    assert_eq!(stitch_vias(&world, shape, &rows(Some(3), 1.0)).unwrap().vias.len(), 9);
    assert_eq!(
        stitch_vias(&world, Item::Shape(5), &rows(Some(3), 1.0)).unwrap_err(),
        NoStitch::NotAnArea
    );
    assert_eq!(
        stitch_vias(&world, Item::Track(0), &rows(Some(3), 1.0)).unwrap_err(),
        NoStitch::NotAnArea
    );
    let unfilled = Board {
        zones: Arc::new(vec![Arc::new(sketch::zone(2, 0, &[]))]),
        ..with_edge()
    };
    assert_eq!(
        stitch_vias(&common::world(&unfilled), Item::Zone(0), &rows(None, 1.0)).unwrap_err(),
        NoStitch::NotFilled
    );
}

#[test]
fn a_track_gets_a_row_either_side_a_clearance_from_its_edges() {
    let board = Board {
        tracks: Arc::new(vec![sketch::track(1, 0, (-4.0, 0.0), (4.0, 0.0))]),
        zones: Arc::new(vec![area(2, (-4.5, -2.0), (4.5, 2.0))]),
        ..with_edge()
    };
    let stitched = shield_tracks(&world(&board), &[Item::Track(0)], &rows(Some(2), 1.0)).unwrap();
    assert_eq!(stitched.vias.len(), 18);
    // Half the track, the clearance and half a via, with a micrometre to spare.
    let away = mm(0.1 + 0.2 + 0.3) + 1_000;
    assert!(
        stitched
            .vias
            .iter()
            .all(|via| via.at.y.abs() == away && via.net == NetId(2))
    );
    let mut history = History::new(board);
    history.apply(&stitched.command.unwrap()).unwrap();
    assert_eq!(history.labels().last(), Some("Shield with vias"));
}

#[test]
fn a_pair_is_shielded_on_its_outsides_only() {
    let board = Board {
        tracks: Arc::new(vec![
            sketch::track(1, 0, (-4.0, 0.0), (4.0, 0.0)),
            sketch::track(2, 0, (-4.0, 0.4), (4.0, 0.4)),
        ]),
        zones: Arc::new(vec![area(3, (-4.5, -2.0), (4.5, 2.0))]),
        ..with_edge()
    };
    let chosen = [Item::Track(0), Item::Track(1)];
    let stitched = shield_tracks(&world(&board), &chosen, &rows(Some(3), 1.0)).unwrap();
    assert_eq!(stitched.vias.len(), 18);
    assert!(stitched.vias.iter().all(|via| via.at.y < 0 || via.at.y > mm(0.4)));
    let world = world(&board);
    assert_eq!(
        shield_tracks(&world, &chosen, &rows(None, 1.0)).unwrap_err(),
        NoStitch::NoNet
    );
    assert_eq!(
        shield_tracks(&world, &[Item::Via(0)], &rows(Some(3), 1.0)).unwrap_err(),
        NoStitch::NoTracks
    );
}
