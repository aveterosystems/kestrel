//! Parts put at places of their own in one step.

mod common;

use common::*;
use ecad_edit::*;
use ecad_model::*;

fn to(part: u32, x: f64, y: f64, angle: f64, side: Side) -> PartPlace {
    PartPlace {
        part,
        place: Placement {
            at: Point::mm(x, y),
            angle,
        },
        side,
    }
}

/// The small board with its connector unlocked.
fn free() -> History {
    let mut h = history();
    let free = Command::Lock {
        items: vec![J1],
        locked: false,
    };
    h.apply(&free).unwrap();
    h
}

#[test]
fn parts_go_to_their_places_in_one_step() {
    let mut h = free();
    let places = vec![to(0, 12.0, 7.0, 90.0, Side::Top), to(1, 30.0, 9.0, -90.0, Side::Bottom)];
    step(&mut h, Command::Place(places.clone()));
    for wanted in places {
        let f = &h.board().footprints[wanted.part as usize];
        assert_eq!((f.place, f.side), (wanted.place, wanted.side));
    }
}

#[test]
fn a_part_comes_out_as_when_turned_and_moved_by_hand() {
    let start = history().board().clone();
    let f = &start.footprints[0];
    let turn = Command::Rotate {
        items: vec![R1],
        about: Pivot::Point(f.place.at),
        angle: 90.0,
    };
    let shift = Command::Move {
        items: vec![R1],
        by: Point::mm(3.0, -2.0),
    };
    let by_hand = shift.on(&turn.on(&start).unwrap().board).unwrap().board;
    let there = by_hand.footprints[0].place;
    let place = Command::Place(vec![PartPlace {
        part: 0,
        place: there,
        side: f.side,
    }]);
    assert_eq!(place.on(&start).unwrap().board.footprints, by_hand.footprints);
}

#[test]
fn a_group_goes_by_the_first_of_its_parts() {
    let mut h = free();
    step(&mut h, Command::Group { items: vec![R1, J1] });
    let way = |b: &Board| b.footprints[1].place.at - b.footprints[0].place.at;
    let before = way(h.board());
    let f = &h.board().footprints[0];
    let place = to(0, 40.0, 40.0, f.place.angle, f.side);
    step(&mut h, Command::Place(vec![place, to(1, 0.0, 0.0, 0.0, Side::Top)]));
    assert_eq!(h.board().footprints[0].place.at, Point::mm(40.0, 40.0));
    assert_eq!(way(h.board()), before);
}

#[test]
fn locked_parts_stay_and_odd_places_are_refused() {
    let mut h = history();
    let before = h.board().footprints[1].clone();
    let outcome = h.apply(&Command::Place(vec![to(1, 1.0, 1.0, 0.0, Side::Top)])).unwrap();
    assert_eq!((outcome.locked, &h.board().footprints[1]), (vec![J1], &before));
    for odd in [
        to(999, 1.0, 1.0, 0.0, Side::Top),
        to(1, 1.0, 1.0, f64::NAN, Side::Top),
        to(1, 1.0, 1.0, 0.0, Side::Inner),
    ] {
        assert!(Command::Place(vec![odd]).on(h.board()).is_err(), "{odd:?}");
    }
}

#[test]
fn gathered_parts_stand_side_by_side_where_the_first_one_was() {
    let mut h = free();
    let before = h.board().clone();
    let parts: Vec<u32> = (0..before.footprints.len() as u32).collect();
    assert!(parts.len() > 1);
    let command = gather(&before, &parts);
    step(&mut h, command);
    let boxes: Vec<Rect> = parts.iter().map(|&n| body(h.board(), Item::Footprint(n))).collect();
    let whole = around(boxes.iter().copied());
    let first = body(&before, Item::Footprint(0)).min;
    assert!((whole.min.x - first.x).abs() <= MM / 5 && (whole.min.y - first.y).abs() <= MM / 5);
    for (n, a) in boxes.iter().enumerate() {
        let (was, is) = (&before.footprints[n], &h.board().footprints[n]);
        assert_eq!((was.side, was.place.angle), (is.side, is.place.angle));
        for b in &boxes[..n] {
            let across = (a.min.x - b.max.x).max(b.min.x - a.max.x);
            let down = (a.min.y - b.max.y).max(b.min.y - a.max.y);
            assert!(across.max(down) >= MM, "{a:?} {b:?}");
        }
    }
}
