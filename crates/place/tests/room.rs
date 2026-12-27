//! What keeps parts away from another besides its courtyard.

mod made;

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use made::*;

const FAB: LayerId = LayerId(5);

/// A board with layers for what is drawn on the top as well.
fn with_drawings(size: (f64, f64), parts: Vec<Footprint>) -> Board {
    let mut board = board(size, parts);
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([layer("F.Fab", LayerKind::Fab)]);
    board
}

/// A part of 6 mm by 6 mm with a pad in its middle that three resistors hang on, which want to be as near as they can.
fn pulled(size: (f64, f64)) -> Board {
    let mut parts = vec![part("J1", (6.0, 6.0), &[(0.0, 0.0, 1)])];
    parts.extend((0..3).map(|n| small(&format!("R{n}"), 1, n + 2)));
    with_drawings(size, parts)
}

/// A shape of the first part, where that part is on the board.
fn drawn(board: &Board, a: (f64, f64), b: (f64, f64)) -> Rect {
    let place = board.footprints[0].place;
    Rect::around([a, b].map(|(x, y)| place.apply(Point::mm(x, y))))
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

#[test]
fn a_body_drawn_past_its_courtyard_keeps_others_off() {
    let mut board = pulled((30.0, 30.0));
    let (from, to) = ((-3.0, -8.0), (3.0, 8.0));
    change(&mut board, 0, |f| {
        f.shapes
            .push(rect(Point::mm(from.0, from.1), Point::mm(to.0, to.1), FAB));
    });
    let (_, after) = placed(&board, vec![]);
    let body = drawn(&after, from, to);
    for n in 1..4 {
        assert!(!overlap(&body, &around(&after, n)), "R{} is in the body", n - 1);
    }
}

#[test]
fn a_part_that_holds_the_board_between_its_contacts_takes_both_sides() {
    let mut board = pulled((30.0, 30.0));
    change(&mut board, 0, |f| {
        let below = Pad {
            number: "2".into(),
            layers: std::iter::once(BOTTOM).collect(),
            ..f.pads[0].clone()
        };
        f.pads.push(below);
    });
    let below = |part| {
        wish(Need::OnSide {
            part,
            side: Side::Bottom,
        })
    };
    let (_, after) = placed(&board, (1..4).map(below).collect());
    for n in 1..4 {
        assert_eq!(after.footprints[n].side, Side::Bottom);
        assert!(
            !overlap(&around(&after, 0), &around(&after, n)),
            "R{} is under it",
            n - 1
        );
    }
}
