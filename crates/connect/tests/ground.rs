//! Which layers are taken for the ground of a board.

mod common;

use std::sync::Arc;

use common::sketch::*;
use ecad_connect::ground_layers;
use ecad_model::*;

const GND: u32 = 1;

/// 100 x 60 mm with ground areas that cover some layers, not filled. The outermost layers are those at the ends.
fn grounded(layers: u8, on: &[u8]) -> Board {
    let mut board = board(layers, 4);
    Arc::make_mut(&mut board.nets)[GND as usize].name = "GND".into();
    board.zones = Arc::new(on.iter().map(|&layer| area(GND, layer, 100.0)).collect());
    board
}

/// An area over the whole height and some of the width.
fn area(net: u32, layer: u8, width: f64) -> Arc<Zone> {
    let corners = [(0.0, 0.0), (width, 0.0), (width, 60.0), (0.0, 60.0)];
    Arc::new(Zone {
        outline: vec![corners.map(at).to_vec()],
        ..zone(net, layer, &[])
    })
}

fn found(board: &Board) -> Vec<u8> {
    ground_layers(board).into_iter().map(|layer| layer.0).collect()
}

#[test]
fn on_two_layers_it_is_the_one_with_less_other_copper() {
    let mut board = grounded(2, &[0, 1]);
    // Of two alike it is the lower.
    assert_eq!(found(&board), [1]);
    board.tracks = Arc::new(vec![
        track(2, 0, (10.0, 10.0), (50.0, 10.0)),
        track(3, 1, (10.0, 20.0), (30.0, 20.0)),
    ]);
    assert_eq!(found(&board), [1]);
    Arc::make_mut(&mut board.tracks).push(track(3, 1, (10.0, 30.0), (60.0, 30.0)));
    assert_eq!(found(&board), [0]);
    // Tracks of the ground itself are no other copper.
    board.tracks = Arc::new(vec![
        track(2, 0, (10.0, 10.0), (20.0, 10.0)),
        track(GND, 1, (10.0, 20.0), (90.0, 20.0)),
    ]);
    assert_eq!(found(&board), [1]);
}

#[test]
fn a_layer_with_little_ground_is_none() {
    let mut board = grounded(2, &[]);
    assert!(found(&board).is_empty());
    // The box round all areas is what counts without an edge. Another net fills it on the upper layer.
    board.zones = Arc::new(vec![area(2, 0, 100.0), area(GND, 1, 40.0)]);
    assert!(found(&board).is_empty());
    board.zones = Arc::new(vec![area(2, 0, 100.0), area(GND, 1, 60.0)]);
    assert_eq!(found(&board), [1]);
}

#[test]
fn on_more_layers_it_is_every_inner_plane() {
    let mut board = grounded(6, &[0, 1, 2, 4, 5]);
    // The third is a signal layer that was filled up.
    let on_third = |n: u8| track(2, 2, (10.0, 5.0 * f64::from(n)), (90.0, 5.0 * f64::from(n)));
    board.tracks = Arc::new(
        (1..8)
            .map(on_third)
            .chain([track(3, 1, (1.0, 1.0), (9.0, 1.0))])
            .collect(),
    );
    assert_eq!(found(&board), [1, 4]);
}

#[test]
fn without_an_inner_plane_it_is_the_best_outer_layer() {
    let mut board = grounded(4, &[0, 3]);
    board.tracks = Arc::new(vec![track(2, 0, (10.0, 10.0), (50.0, 10.0))]);
    assert_eq!(found(&board), [3]);
}
