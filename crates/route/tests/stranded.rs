//! Tracks once a part has moved.

mod common;

use std::sync::Arc;

use common::sketch::{pad, part, track, via};
use common::*;
use ecad_edit::Item;
use ecad_model::*;
use ecad_route::stranded;

/// Three pads of a net in a row, 10 mm apart, joined by tracks. Beside the last track lies another on the back, between
/// two vias.
fn joined() -> Board {
    let own = |x| Arc::new(part((x, 0.0), vec![pad(1, (0.0, 0.0))]));
    Board {
        footprints: Arc::new(vec![own(0.0), own(10.0), own(20.0)]),
        tracks: Arc::new(vec![
            track(1, 0, (0.0, 0.0), (5.0, 0.0)),
            track(1, 0, (5.0, 0.0), (10.0, 0.0)),
            track(1, 0, (10.0, 0.0), (20.0, 0.0)),
            // Of another net, where the last part goes.
            track(2, 0, (20.0, 8.0), (30.0, 8.0)),
            track(2, 0, (20.0, 12.0), (30.0, 12.0)),
            // One that led nowhere before is nobody's business.
            track(1, 0, (0.0, 20.0), (5.0, 20.0)),
            track(1, BOTTOM.0, (15.0, 0.0), (18.0, 0.0)),
        ]),
        vias: Arc::new(vec![via(1, (0, 3), (15.0, 0.0)), via(1, (0, 3), (18.0, 0.0))]),
        ..board()
    }
}

fn after(board: &Board, moved: usize, to: (f64, f64)) -> Board {
    let mut now = board.clone();
    Arc::make_mut(&mut Arc::make_mut(&mut now.footprints)[moved]).place.at = Point::mm(to.0, to.1);
    now
}

#[test]
fn what_led_to_a_part_goes_up_to_the_next_that_it_joins() {
    let board = joined();
    let now = world(&after(&board, 0, (0.0, 10.0)));
    assert_eq!(stranded(&board, &now, &[0]), [Item::Track(0), Item::Track(1)]);
    // The part between two others: neither of its tracks has two ends then, but they still meet each other.
    let now = world(&after(&board, 1, (10.0, 10.0)));
    assert_eq!(stranded(&board, &now, &[1]), []);
    // Near enough to be joined still.
    let now = world(&after(&board, 0, (0.1, 0.0)));
    assert_eq!(stranded(&board, &now, &[0]), []);
}

#[test]
fn a_via_held_only_by_tracks_inside_its_own_ring_goes_too() {
    let mut board = joined();
    // From the first pad over a via to the back, where a short track lies within the ring of the via.
    board.tracks = Arc::new(vec![
        track(1, 0, (0.0, 0.0), (0.0, 5.0)),
        track(1, BOTTOM.0, (0.0, 5.0), (0.1, 5.1)),
        track(1, BOTTOM.0, (0.1, 5.1), (10.0, 5.1)),
        track(1, BOTTOM.0, (10.0, 5.1), (10.0, 0.0)),
    ]);
    board.vias = Arc::new(vec![via(1, (0, 3), (0.0, 5.0)), via(1, (0, 3), (10.0, 0.0))]);
    let now = world(&after(&board, 1, (10.0, 20.0)));
    assert_eq!(stranded(&board, &now, &[1]).len(), 6);
}

#[test]
fn a_ring_that_no_pad_is_left_on_goes_too() {
    let mut board = joined();
    let ring = |layer| track(1, layer, (0.0, 5.0), (1.0, 5.0));
    // Two vias side by side for the current, on the way between the first two pads.
    board.tracks = Arc::new(vec![
        track(1, 0, (0.0, 0.0), (0.0, 5.0)),
        ring(0),
        ring(BOTTOM.0),
        track(1, BOTTOM.0, (1.0, 5.0), (10.0, 5.0)),
        track(1, BOTTOM.0, (10.0, 5.0), (10.0, 0.0)),
    ]);
    board.vias = Arc::new(
        [(0.0, 5.0), (1.0, 5.0), (10.0, 0.0)]
            .map(|at| via(1, (0, 3), at))
            .to_vec(),
    );
    let mut moved = after(&board, 0, (0.0, 20.0));
    moved = after(&moved, 1, (10.0, 20.0));
    assert_eq!(stranded(&board, &world(&moved), &[0, 1]).len(), 8);
}

#[test]
fn what_lies_under_a_moved_pad_goes_and_what_is_locked_stays() {
    let mut board = joined();
    let now = world(&after(&board, 2, (25.0, 8.0)));
    let gone = stranded(&board, &now, &[2]);
    let of_net = [Item::Track(2), Item::Track(6), Item::Via(0), Item::Via(1)];
    assert!(of_net.iter().all(|item| gone.contains(item)), "{gone:?}");
    assert!(gone.contains(&Item::Track(3)) && gone.len() == 5, "{gone:?}");
    for track in Arc::make_mut(&mut board.tracks) {
        track.locked = true;
    }
    let now = world(&after(&board, 2, (25.0, 8.0)));
    assert_eq!(stranded(&board, &now, &[2]), []);
}
