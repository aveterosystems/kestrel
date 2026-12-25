//! Nothing is laid outside of the board, however its edge is drawn.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, line, pad, part, track, via};
use common::*;
use ecad_model::*;
use ecad_route::*;

const MODES: [Mode; 3] = [Mode::Mark, Mode::Stop, Mode::WalkAround];

fn frame((left, top): At, (right, bottom): At) -> Vec<Shape> {
    let corners = [(left, top), (right, top), (right, bottom), (left, bottom), (left, top)];
    corners.windows(2).map(|w| line(EDGE, 0, w[0], w[1])).collect()
}

/// Two boards beside each other, the first with a cut-out in its middle, and a track on each.
fn two_boards() -> Board {
    let frames = [
        frame((0.0, 0.0), (20.0, 20.0)),
        frame((8.0, 8.0), (12.0, 12.0)),
        frame((30.0, 0.0), (50.0, 20.0)),
    ];
    Board {
        shapes: Arc::new(frames.concat()),
        tracks: Arc::new(vec![
            track(1, 0, (2.0, 10.0), (4.0, 10.0)),
            track(2, 0, (32.0, 10.0), (34.0, 10.0)),
        ]),
        ..board()
    }
}

fn is_on_board(p: Point) -> bool {
    let is_in = |a: At, b: At| Rect::around([at(a), at(b)]).contains(p);
    let first = is_in((0.0, 0.0), (20.0, 20.0)) && !is_in((8.0, 8.0), (12.0, 12.0));
    first || is_in((30.0, 0.0), (50.0, 20.0))
}

fn place(board: &Board, to: At, mode: Mode) -> Result<PlacedVia, NoVia> {
    let options = ViaOptions {
        net: Some(NetId(1)),
        kind: ViaKind::Through,
        span: (TOP, BOTTOM),
        size: None,
        mode,
        reach: 0,
    };
    place_via(&world(board), at(to), &options)
}

#[test]
fn a_via_outside_is_refused_or_brought_back() {
    let board = two_boards();
    // Beside the first board, between the two, and in the cut-out.
    for (outside, near) in [
        ((-5.0, 10.0), (0.8, 10.0)),
        ((26.0, 10.0), (30.8, 10.0)),
        ((9.0, 10.0), (7.2, 10.0)),
    ] {
        for mode in [Mode::Mark, Mode::Stop] {
            let refusal = place(&board, outside, mode).unwrap_err();
            assert!(matches!(refusal, NoVia::NoRoom(Some(clash)) if clash.kind == ClashKind::Outside));
            assert_eq!(refusal.to_string(), "This is outside the board.");
        }
        let placed = place(&board, outside, Mode::WalkAround).unwrap().via.at;
        // Half the via, and the 0.5 mm that is usual for the edge.
        assert!(placed.distance(at(near)) < 10.0, "{placed:?} for {outside:?}");
    }
    for mode in MODES {
        assert_eq!(place(&board, (40.0, 5.0), mode).unwrap().via.at, at((40.0, 5.0)));
    }
}

#[test]
fn a_route_stays_on_its_board() {
    for mode in MODES {
        for outside in [(-5.0, 10.0), (25.0, 10.0), (10.0, 10.0), (40.0, 10.0)] {
            let options = Options {
                mode,
                ..Options::on(TOP)
            };
            let mut route = start_with(&two_boards(), (4.0, 10.0), options);
            route.move_to(at(outside));
            route.change_layer(BOTTOM, Through::All);
            let fixed = route.fix();
            assert_eq!(fixed == Fixed::Nothing, mode == Mode::Mark, "{mode:?} to {outside:?}");
            let laid = route.preview().fixed;
            let places = laid.tracks.iter().flat_map(|track| <[Point; 2]>::from(ends(track)));
            let all: Vec<Point> = places.chain(laid.vias.iter().map(|via| via.at)).collect();
            assert!(all.iter().all(|&p| is_on_board(p)), "{mode:?} to {outside:?}: {all:?}");
        }
    }
}

#[test]
fn a_route_does_not_start_outside() {
    for mode in MODES {
        let options = Options {
            mode,
            ..Options::on(TOP)
        };
        for outside in [(25.0, 5.0), (10.0, 10.0)] {
            let refusal = Route::start(world(&two_boards()), at(outside), options.clone())
                .err()
                .unwrap();
            assert_eq!(refusal.to_string(), "This is outside the board.");
        }
    }
}

#[test]
fn a_via_is_not_dragged_off_the_board() {
    let mut board = two_boards();
    board.vias = Arc::new(vec![via(1, (0, 3), (4.0, 10.0))]);
    for mode in MODES {
        for outside in [(-5.0, 10.0), (10.0, 10.0), (25.0, 30.0)] {
            let options = DragOptions {
                layer: TOP,
                mode,
                reach: 0,
            };
            let mut drag = Drag::start(world(&board), at((4.0, 10.0)), options).unwrap();
            drag.move_to(at((5.0, 5.0)));
            let laid = drag.move_to(at(outside)).laid;
            assert!(is_on_board(laid.vias[0].at), "{mode:?} to {outside:?}: {:?}", laid.vias);
        }
    }
}

#[test]
fn an_edge_that_is_not_closed_limits_nothing_beyond_itself() {
    let mut open = two_boards();
    // The cut-out alone would make the board that hole.
    let mut shapes = frame((8.0, 8.0), (12.0, 12.0));
    shapes.extend(frame((0.0, 0.0), (20.0, 20.0)).into_iter().skip(1));
    open.shapes = Arc::new(shapes);
    let none = Board {
        shapes: Default::default(),
        ..two_boards()
    };
    for board in [open, none] {
        for to in [(-5.0, 10.0), (5.0, 5.0)] {
            assert_eq!(place(&board, to, Mode::Stop).unwrap().via.at, at(to));
        }
    }
}

#[test]
fn a_loose_line_on_the_board_does_not_open_it() {
    let mut board = two_boards();
    Arc::make_mut(&mut board.shapes).push(line(EDGE, 0, (3.0, 3.0), (5.0, 3.0)));
    assert!(place(&board, (25.0, 5.0), Mode::Stop).is_err());
    assert!(place(&board, (4.0, 5.0), Mode::Stop).is_ok());
}

#[test]
fn a_footprint_can_cut_a_hole_into_the_board() {
    let mut board = two_boards();
    let mut slot = part((40.0, 10.0), vec![pad(1, (4.0, 0.0))]);
    slot.shapes = frame((-1.0, -1.0), (1.0, 1.0));
    board.footprints = Arc::new(vec![Arc::new(slot)]);
    assert!(place(&board, (40.0, 10.0), Mode::Stop).is_err());
    let back = place(&board, (40.0, 10.5), Mode::WalkAround).unwrap().via.at;
    assert!(back.distance(at((40.0, 11.8))) < 10.0, "{back:?}");
}
