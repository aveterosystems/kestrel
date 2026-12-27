//! How a part stands on the board, as the assistant is told before it moves it.

mod common;

use std::sync::Arc;

use common::{board, sketch};
use ecad_actions::standing::Standing;
use ecad_model::*;

/// The small board with U1 as a connector whose body reaches 4 mm out over its pads to the left, with a line for the
/// edge of the board 3 mm out if `is_marked`.
fn with_connector(is_marked: bool) -> Board {
    let mut board = board();
    let first = board.layers.len() as u8;
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([layer("F.Fab", LayerKind::Fab), layer("Dwgs.User", LayerKind::User)]);
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    part.properties[0].value = "J1".into();
    let corners = [(-4., -4.), (1., -4.), (1., 4.), (-4., 4.), (-4., -4.)];
    let sides = corners.windows(2).map(|ends| sketch::line(first, 0, ends[0], ends[1]));
    part.shapes = sides.collect();
    if is_marked {
        part.shapes.push(sketch::line(first + 1, 0, (-3., -5.), (-3., 5.)));
        part.texts.push(common::name_on(LayerId(first + 1), "PCB Edge"));
    }
    board
}

fn said(board: &Board) -> String {
    Standing::of(board, 0).unwrap().in_words()
}

#[test]
fn a_connector_says_which_way_it_opens_and_where_the_edge_belongs() {
    // It is at x -6, y 0 mm.
    let mut board = with_connector(true);
    let words = said(&board);
    assert!(
        words.ends_with("Opens to the left. Its edge line is at x -9 mm, and 1 mm of it go over that."),
        "{words}"
    );
    // Turned a quarter anticlockwise, the left is at the bottom.
    let turned = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    turned.place.angle = 90.0;
    turned.pads.iter_mut().for_each(|pad| pad.angle += 90.0);
    let words = said(&board);
    assert!(
        words.ends_with("Opens to the bottom. Its edge line is at y 3 mm, and 1 mm of it go over that."),
        "{words}"
    );
}

#[test]
fn what_nothing_shows_is_not_said() {
    let words = said(&with_connector(false));
    assert!(words.ends_with("Opens to the left."), "{words}");
    // The pins of U2 are three in a row, and it has no drawing.
    let of = Standing::of(&board(), 1).unwrap();
    assert_eq!((of.opening, of.own_edge), (None, None));
    let (name, at) = of.pin_one.unwrap();
    assert_eq!((name.as_str(), at), ("1", Point::new(mm(6.0), mm(-3.0))));
    assert_eq!(Standing::of(&board(), 9), None);
}
