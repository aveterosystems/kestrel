//! Vias beside the solder pads of their own net, whose holes would draw the solder away.

use std::sync::Arc;

use ecad_model::*;

use crate::common::sketch::{self, At};
use crate::common::{self, BOTTOM};
use crate::crossing::area;
use crate::{after, faults, few, routed};

/// A square pad of net 1 on the top, and an area of it on the bottom with a pad of its own.
fn board(size: f64, used_as: PadUse) -> Board {
    let mut board = common::with_edge();
    let pad = Pad {
        shape: PadShape::Rect,
        size: (mm(size), mm(size)),
        used_as,
        ..sketch::pad(1, (0., 0.))
    };
    let below = Pad {
        layers: sketch::on(&[BOTTOM.0]),
        ..sketch::pad(1, (4., 4.))
    };
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0., 0.), vec![pad, below]))]);
    board.zones = Arc::new(vec![Arc::new(area(BOTTOM))]);
    board
}

/// From the edge of the pad to that of the hole of the only via, below zero on the pad.
fn from_pad(board: &Board, size: f64) -> f64 {
    let many = routed(board, &few());
    assert_eq!((many.wanted, many.open.len(), many.laid.vias.len()), (1, 0, 1));
    assert_eq!(faults(&after(board, &many)), []);
    let via = &many.laid.vias[0];
    let past = |at: Nm| to_mm(at.abs()) - size / 2.;
    let (x, y) = (past(via.at.x), past(via.at.y));
    let edge = if x > 0. && y > 0. { x.hypot(y) } else { x.max(y) };
    edge - to_mm(via.drill) / 2.
}

#[test]
fn a_hole_stays_a_quarter_of_a_millimetre_from_the_pad() {
    let gap = from_pad(&board(0.6, PadUse::Plain), 0.6);
    assert!((0.249..0.5).contains(&gap), "{gap}");
}

#[test]
fn it_goes_nearer_where_there_is_no_other_room_but_not_into_the_pad() {
    let mut board = board(0.6, PadUse::Plain);
    let wall = |place: At, size: At| Pad {
        shape: PadShape::Rect,
        size: (mm(size.0), mm(size.1)),
        ..sketch::pad(0, place)
    };
    // They leave a square of 2.2 mm on the top.
    let walls = vec![
        wall((-1.5, 0.), (0.8, 3.8)),
        wall((1.5, 0.), (0.8, 3.8)),
        wall((0., -1.5), (2.2, 0.8)),
        wall((0., 1.5), (2.2, 0.8)),
    ];
    Arc::make_mut(&mut board.footprints).push(Arc::new(sketch::part((0., 0.), walls)));
    let many = routed(&board, &few());
    assert_eq!((many.open.len(), many.laid.vias.len()), (0, 1));
    let at = many.laid.vias[0].at;
    let gap = to_mm(at.x.abs().max(at.y.abs())) - 0.3 - 0.15;
    assert!((-0.001..0.249).contains(&gap), "{gap}");
}

#[test]
fn only_a_pad_for_heat_has_a_hole_in_it_however_large_others_are() {
    let gap = from_pad(&board(3., PadUse::Plain), 3.);
    assert!(gap > 0.249, "{gap}");
    let gap = from_pad(&board(3., PadUse::Heatsink), 3.);
    assert!(gap < 0., "{gap}");
}
