//! The small parts at the pins of a connector stand in rows in front of them, or at the ends of them.

mod made;

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use made::*;

/// A connector with four pins 2.5 mm apart and a part on each, those of the outer pins listed first.
fn at_a_connector(rows: Vec<Vec<u32>>) -> (Board, Wish) {
    let pins: Vec<_> = (0..4).map(|n| (0.0, 2.5 * f64::from(n) - 3.75, n + 1)).collect();
    let mut parts = vec![part("J1", (4.0, 12.0), &pins)];
    parts.extend([4, 1, 3, 2].map(|net| small(&format!("R{net}"), 10 + net, net)));
    let mut board = board((40.0, 40.0), parts);
    made::put(&mut board, 0, 3.0, 20.0);
    let row = |row: Vec<u32>| Row {
        parts: row.into_iter().map(|part| PadRef { part, pad: 1 }).collect(),
        is_beside: false,
    };
    let need = Need::InFront {
        part: 0,
        faces: 0.0,
        rows: rows.into_iter().map(row).collect(),
    };
    (board, wish(need))
}

#[test]
fn small_parts_stand_square_in_front_of_the_pins_of_a_connector_that_stays() {
    let (board, wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    let (_, after) = placed(&board, vec![wish]);
    assert_eq!(after.footprints[0].place, board.footprints[0].place);
    for (part, pin) in [(1, 3), (2, 0), (3, 2), (4, 1)] {
        let (own, near, far) = (pad(&after, 0, pin), pad(&after, part, 1), pad(&after, part, 0));
        assert!((own.y - near.y).abs() < 2 && (near.y - far.y).abs() < 2, "part {part}");
        assert!(own.x < near.x && near.x < far.x, "part {part}");
        assert_eq!(near.x, pad(&after, 1, 1).x, "they are in line");
    }
}

#[test]
fn no_part_of_a_row_stands_over_the_edge_of_the_board() {
    let (mut board, wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    // The edge goes through the row.
    made::put(&mut board, 0, 37.0, 20.0);
    let (_, after) = placed(&board, vec![wish]);
    let outline = Rect::around([Point::ZERO, Point::mm(40.0, 40.0)]);
    assert!((1..5).all(|part| (0..2).all(|n| outline.contains(pad(&after, part, n)))));
}

#[test]
fn the_second_row_stands_behind_the_first_and_one_in_the_way_goes_elsewhere() {
    let (mut board, wish) = at_a_connector(vec![vec![1, 2], vec![3, 4]]);
    let (_, after) = placed(&board, vec![wish.clone()]);
    assert!(pad(&after, 3, 1).x > pad(&after, 1, 0).x);
    // Nothing may be in front of the first pin.
    board.zones = Arc::new(vec![Arc::new(made::keepout((4.0, 14.0), (12.0, 17.0)))]);
    let (_, after) = placed(&board, vec![wish]);
    assert!((pad(&after, 2, 1).y - pad(&after, 0, 0).y).abs() > 2);
    assert!((pad(&after, 1, 1).y - pad(&after, 0, 3).y).abs() < 2);
}

#[test]
fn a_board_without_room_for_rows_is_placed_all_the_same() {
    let (mut board, wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    // The connector moves, and with the row it is wider than the board.
    made::put(&mut board, 0, -100.0, -100.0);
    board.shapes = Arc::new(vec![rect(Point::ZERO, Point::mm(6.6, 20.0), EDGE)]);
    let (_, after) = placed(&board, vec![wish]);
    let outline = Rect::around([Point::ZERO, Point::mm(6.6, 20.0)]);
    assert!((0..5).all(|n| outline.contains(after.footprints[n].place.at)));
}

#[test]
fn parts_wider_than_their_pins_stand_beside_each_other() {
    let (mut board, wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    made::change(&mut board, 0, |f| {
        f.pads.iter_mut().for_each(|pad| pad.at.y /= 2);
    });
    let (_, after) = placed(&board, vec![wish]);
    let mut at = [2, 4, 3, 1].map(|part| pad(&after, part, 1).y);
    assert!(at.is_sorted(), "in the order of their pins: {at:?}");
    at.iter_mut().for_each(|y| *y -= mm(20.0));
    assert!(
        (at[0] + at[3]).abs() < 10 && (at[1] + at[2]).abs() < 10,
        "even on both sides: {at:?}"
    );
}

#[test]
fn what_guards_a_line_stands_beside_it_with_its_other_pad_out_of_the_way() {
    let (mut board, mut wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    let Need::InFront { rows, .. } = &mut wish.need else {
        unreachable!()
    };
    rows[0].is_beside = true;
    let guards = |board: &Board| {
        let (_, after) = placed(board, vec![wish.clone()]);
        [2, 4, 3, 1].map(|part| [pad(&after, part, 1), pad(&after, part, 0)])
    };
    for [near, far] in guards(&board) {
        assert!((near.x - far.x).abs() < 2 && near.y != far.y, "across the lines");
    }
    // Pins closer together than the parts are long: the guards face each other, with the lines between them.
    made::change(&mut board, 0, |f| {
        f.pads.iter_mut().for_each(|pad| pad.at.y /= 2);
    });
    let at = guards(&board);
    let ups: Vec<bool> = at.iter().map(|[near, far]| far.y > near.y).collect();
    assert_eq!(ups, [false, false, true, true]);
    assert!(at.is_sorted_by_key(|[near, _]| near.y), "in the order of their pins");
}

#[test]
fn at_the_end_of_the_pins_each_line_runs_straight_past_the_parts_of_every_row() {
    let (mut board, _) = at_a_connector(Vec::new());
    // Each line has a part in both rows, those of the second listed the other way round.
    let parts = Arc::make_mut(&mut board.footprints);
    parts.extend([1, 2, 3, 4].map(|net| Arc::new(small(&format!("D{net}"), 10 + net, net))));
    made::put(&mut board, 0, 20.0, 12.0);
    made::change(&mut board, 0, |f| {
        f.pads.iter_mut().for_each(|pad| pad.at.x += mm(1.5));
    });
    let row = |parts: [u32; 4]| Row {
        parts: parts.map(|part| PadRef { part, pad: 1 }).to_vec(),
        is_beside: true,
    };
    let need = Need::InFront {
        part: 0,
        faces: 270.0,
        rows: vec![row([1, 2, 3, 4]), row([8, 7, 6, 5])],
    };
    let (_, after) = placed(&board, vec![wish(need)]);
    let mut lines = Vec::new();
    for (first, second) in [(1, 8), (3, 7), (4, 6), (2, 5)] {
        let [near, far] = [1, 0].map(|n| pad(&after, first, n));
        assert!((near.x - pad(&after, second, 1).x).abs() < 2, "straight past both");
        assert!(
            (near.y - far.y).abs() < 2 && far.x < near.x,
            "the other pad is off to the same side"
        );
        lines.push(near.x);
    }
    let apart: Vec<Nm> = lines.windows(2).map(|two| two[0] - two[1]).collect();
    assert!(
        apart.iter().all(|by| (by - apart[0]).abs() < 2 && *by > 0),
        "evenly: {apart:?}"
    );
}

#[test]
fn at_the_end_of_a_row_of_pins_the_nearest_pin_has_its_part_at_the_outside() {
    let (mut board, mut wish) = at_a_connector(vec![vec![1, 2, 3, 4]]);
    let Need::InFront { faces, .. } = &mut wish.need else {
        unreachable!()
    };
    // Down past the last pin, with the body of the connector to the left of its pins.
    *faces = 270.0;
    made::put(&mut board, 0, 20.0, 20.0);
    made::change(&mut board, 0, |f| {
        f.pads.iter_mut().for_each(|pad| pad.at.x += mm(1.5));
    });
    let (_, after) = placed(&board, vec![wish.clone()]);
    let at = [1, 3, 4, 2].map(|part| pad(&after, part, 1));
    assert!(at.iter().all(|at| at.y > pad(&after, 0, 3).y), "{at:?}");
    assert!(at.is_sorted_by_key(|at| -at.x), "no line crosses another: {at:?}");
    // Something is in the way of the first of them, and all go past it together.
    board.zones = Arc::new(vec![Arc::new(made::keepout((20.0, 28.0), (26.0, 40.0)))]);
    let (_, past) = placed(&board, vec![wish]);
    let past = [1, 3, 4, 2].map(|part| pad(&past, part, 1));
    let steps = |at: [Point; 4]| [1, 2, 3].map(|n| at[n - 1] - at[n]);
    assert_eq!(steps(past), steps(at));
    assert!(past.iter().all(|at| at.x < mm(20.0)), "{past:?}");
}
