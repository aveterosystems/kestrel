//! What is wished for comes true, by the places the parts have on the board.

mod made;

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use made::*;

/// A chip in the middle of the parts, and small ones that all hang on it.
fn chip_and(count: u32) -> Board {
    let pins: Vec<(f64, f64, u32)> = (0..count).map(|n| (-3.0 + f64::from(n), -3.5, n + 1)).collect();
    let mut parts = vec![part("U1", (8.0, 8.0), &pins)];
    parts.extend((0..count).map(|n| small(&format!("C{n}"), n + 1, 20)));
    board((50.0, 40.0), parts)
}

#[test]
fn a_capacitor_goes_next_to_its_pin() {
    let mut board = chip_and(4);
    // The wire alone would have it on the other side of the board.
    made::change(&mut board, 1, |f| f.pads[0].net = NetId(19));
    let near = Need::Near {
        thing: Thing::Pad(PadRef { part: 1, pad: 0 }),
        to: PadRef { part: 0, pad: 0 },
        distance: mm(2.0),
    };
    let (layout, after) = placed(&board, vec![wish(near)]);
    assert!(pad(&after, 1, 0).distance(pad(&after, 0, 0)) <= 2.0e6);
    assert_eq!((layout.measures.wishes[0].wish, layout.measures.wishes[0].off), (0, 0));
}

#[test]
fn a_loop_is_small() {
    let loop_of = |board: &Board| {
        let corners = [pad(board, 0, 0), pad(board, 1, 0), pad(board, 1, 1), pad(board, 2, 0)];
        let next = corners.iter().cycle().skip(1);
        let twice: f64 = corners
            .iter()
            .zip(next)
            .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
            .sum();
        twice.abs() / 2e12
    };
    let board = chip_and(4);
    let pads = [(0, 0), (1, 0), (1, 1), (2, 0)].map(|(part, pad)| PadRef { part, pad });
    let without = loop_of(&placed(&board, vec![]).1);
    let with = loop_of(&placed(&board, vec![wish(Need::Loop(pads.to_vec()))]).1);
    assert!(
        with <= without && with < 10.0,
        "{with} mm², and {without} mm² without the wish"
    );
}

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

#[test]
fn a_line_keeps_its_order() {
    for run in [Run::Across, Run::Down] {
        let parts = vec![3, 1, 4, 2];
        let (_, after) = placed(
            &chip_and(4),
            vec![wish(Need::Line {
                parts: parts.clone(),
                run,
            })],
        );
        let at = |part: &u32| after.footprints[*part as usize].place.at;
        let (along, beside): (Vec<Nm>, Vec<Nm>) = match run {
            Run::Down => parts.iter().map(at).map(|p| (p.y, p.x)).unzip(),
            _ => parts.iter().map(at).map(|p| (p.x, p.y)).unzip(),
        };
        assert!(along.is_sorted() || along.iter().rev().is_sorted(), "{along:?}");
        assert!(
            beside.iter().max().unwrap() - beside.iter().min().unwrap() <= mm(0.5),
            "{beside:?}"
        );
    }
}

#[test]
fn a_group_stays_together() {
    // Each on its own net, so nothing but the wish draws them together.
    let lone = |n: u32| small(&format!("R{n}"), 2 * n + 1, 2 * n + 2);
    let board = board((60.0, 60.0), (0..8).map(lone).collect());
    let (_, after) = placed(&board, vec![wish(Need::Together(vec![1, 4, 6]))]);
    let all = [1, 4, 6]
        .iter()
        .fold(Rect::EMPTY, |all, &n| all.union(around(&after, n)));
    assert!(all.max.x - all.min.x + all.max.y - all.min.y <= mm(12.0), "{all:?}");
}

#[test]
fn parts_go_to_the_area_that_is_theirs() {
    // The nets draw them to the chip, and the areas lie away from it on either side.
    let board = chip_and(6);
    let areas = [((2.0, 28.0), (16.0, 38.0)), ((34.0, 2.0), (48.0, 12.0))];
    let area = |n: usize| {
        Rect::around([
            Point::mm(areas[n].0.0, areas[n].0.1),
            Point::mm(areas[n].1.0, areas[n].1.1),
        ])
    };
    let own = [vec![1, 2, 3], vec![4, 5, 6]];
    let wishes = [0, 1].map(|n| {
        wish(Need::Within {
            parts: own[n].clone(),
            area: area(n),
            firm: true,
        })
    });
    let (layout, after) = placed(&board, wishes.to_vec());
    for (n, own) in own.iter().enumerate() {
        let is_inside = |part: &u32| {
            let around = around(&after, *part as usize);
            area(n).contains(around.min) && area(n).contains(around.max)
        };
        assert!(own.iter().all(is_inside), "{n}");
    }
    assert!(layout.measures.wishes.iter().all(|wish| wish.off == 0));
}

#[test]
fn a_connector_faces_out_of_the_board() {
    // Whatever angle it has been given, its plug is on the left in its own drawing.
    for angle in [0.0, 90.0, 180.0] {
        let mut board = chip_and(2);
        change(&mut board, 1, |f| f.place.angle = angle);
        let overhang = mm(1.0);
        let edge = Need::Edge {
            part: 1,
            faces: 180.0,
            overhang,
        };
        let (_, after) = placed(&board, vec![wish(edge)]);
        let f = &after.footprints[1];
        let front = f.place.apply(Point::mm(-1.5, 0.0));
        let out = [-front.x, -front.y, front.x - mm(50.0), front.y - mm(40.0)];
        assert!(
            out.iter().any(|&by| (by - overhang).abs() <= mm(0.1)),
            "{front:?} at {:?}",
            f.place
        );
    }
}

#[test]
fn others_keep_off_the_room_beside_a_part() {
    // The small parts hang on the pins along the top of the chip, whatever angle it has been given.
    for angle in [0.0, 90.0, 180.0] {
        let mut board = chip_and(3);
        change(&mut board, 0, |f| f.place.angle = angle);
        let room = Rect::around([Point::mm(-4.0, -7.0), Point::mm(4.0, -4.0)]);
        let in_the_way = |wishes: Vec<Wish>| {
            let (_, after) = placed(&board, wishes);
            let chip = after.footprints[0].place;
            let own = |p: Point| (p - chip.at).rotated(-chip.angle);
            let boxes = (1..=3).map(|n| around(&after, n));
            let boxes = boxes.map(|r| Rect::around([own(r.min), own(r.max)]));
            boxes.filter(|r| r.grown(-mm(0.1)).intersects(&room)).count()
        };
        assert!(in_the_way(vec![]) > 0);
        let free = Need::Free {
            part: 0,
            faces: 90.0,
            depth: mm(3.0),
        };
        assert_eq!(in_the_way(vec![wish(free)]), 0, "{angle}");
    }
}

#[test]
fn two_parts_keep_apart() {
    let (_, after) = placed(
        &chip_and(2),
        vec![wish(Need::Apart {
            a: 0,
            b: 1,
            distance: mm(12.0),
        })],
    );
    let (a, b) = (around(&after, 0), around(&after, 1));
    let across = (b.min.x - a.max.x).max(a.min.x - b.max.x);
    let down = (b.min.y - a.max.y).max(a.min.y - b.max.y);
    let gap = (across.max(0) as f64)
        .hypot(down.max(0) as f64)
        .max(across.max(down) as f64);
    assert!(gap >= 11.9e6, "{gap}");
}

#[test]
fn sides_and_angles_are_as_asked() {
    let wishes = vec![
        wish(Need::OnSide {
            part: 1,
            side: Side::Bottom,
        }),
        wish(Need::SameSide(vec![1, 2])),
        wish(Need::Turned { part: 3, angle: 45.0 }),
    ];
    let (_, after) = placed(&chip_and(3), wishes);
    let sides: Vec<Side> = after.footprints.iter().map(|f| f.side).collect();
    assert_eq!(sides, [Side::Top, Side::Bottom, Side::Bottom, Side::Top]);
    assert_eq!(after.footprints[3].place.angle.rem_euclid(360.0), 45.0);
}

#[test]
fn a_wish_about_nothing_is_refused() {
    let board = chip_and(2);
    let rules = rules(&board);
    let pad = |part, pad| PadRef { part, pad };
    for need in [
        Need::Together(vec![0, 99]),
        Need::Loop(vec![pad(0, 0), pad(1, 99)]),
        Need::OnSide {
            part: 0,
            side: Side::Inner,
        },
        Need::Turned {
            part: 0,
            angle: f64::NAN,
        },
        Need::Alike(vec![vec![0], vec![1, 2]]),
    ] {
        let wishes = vec![wish(Need::Together(vec![0, 1])), wish(need.clone())];
        let request = Request {
            wishes: wishes.clone(),
            ..Request::new(&rules)
        };
        assert_eq!(
            place(&request, &Progress::default()).unwrap_err(),
            Error::BadWish(1),
            "{need:?}"
        );
        assert_eq!(measure(&rules, &wishes).unwrap_err(), Error::BadWish(1));
    }
    // One with too few parts asks for nothing.
    let empty = [
        Need::Loop(vec![]),
        Need::Together(vec![]),
        Need::SameSide(vec![]),
        Need::Alike(vec![vec![], vec![]]),
    ];
    placed(&board, empty.map(wish).to_vec());
}

/// Two terminal blocks with 4 mm to spare on the only edge that is free, whose wires pull the first too far along it.
/// If it stays there, the other is off its edge for good.
#[test]
fn two_connectors_share_an_edge() {
    let row = |name: &str, size: (f64, f64), net: u32| {
        part(
            name,
            size,
            &[(-5.0, 0.0, net), (0.0, 0.0, net + 1), (5.0, 0.0, net + 2)],
        )
    };
    let block = (16.0, 10.0);
    let (first, other) = (row("K1", (12.0, 2.0), 1), row("K2", (12.0, 2.0), 4));
    let mut board = board(
        (42.0, 34.0),
        vec![row("J1", block, 1), row("J2", block, 4), first, other],
    );
    put(&mut board, 2, 21.0, 5.0);
    put(&mut board, 3, 21.0, 10.0);
    let strips = [
        ((0.0, 0.0), (42.0, 3.0)),
        ((0.0, 0.0), (3.0, 34.0)),
        ((39.0, 0.0), (42.0, 34.0)),
    ];
    board.zones = Arc::new(strips.map(|(from, to)| Arc::new(keepout(from, to))).to_vec());
    let rules = rules(&board);
    let at_the_edge = |part: u32| {
        wish(Need::Edge {
            part,
            faces: 270.0,
            overhang: 0,
        })
    };
    let request = Request {
        which: Which::Outside,
        wishes: vec![at_the_edge(0), at_the_edge(1)],
        ..Request::new(&rules)
    };
    let layout = place(&request, &Progress::default()).unwrap().remove(0);
    assert!(layout.measures.wishes.iter().all(|met| met.off <= AT_EDGE));
}

#[test]
fn the_circuits_of_a_supply_are_along_one_edge() {
    // Each hangs on a connector at another edge, which alone would draw them apart.
    let mut parts = vec![
        part("J1", (3.0, 6.0), &[(0.0, 0.0, 1)]),
        part("J2", (3.0, 6.0), &[(0.0, 0.0, 2)]),
    ];
    parts.extend([small("U1", 1, 10), small("U2", 2, 10)]);
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 0, 3.0, 20.0);
    made::put(&mut board, 1, 57.0, 20.0);
    let from_edges = |board: &Board| {
        let at = [2, 3].map(|part| board.footprints[part].place.at);
        let gaps = [
            at.map(|p| p.x),
            at.map(|p| mm(60.0) - p.x),
            at.map(|p| p.y),
            at.map(|p| mm(40.0) - p.y),
        ];
        gaps.into_iter().map(|gaps| gaps[0].max(gaps[1])).min().unwrap()
    };
    let without = from_edges(&placed(&board, vec![]).1);
    let with = from_edges(&placed(&board, vec![wish(Need::AtOneEdge(vec![2, 3]))]).1);
    assert!(
        with < mm(3.0) && with < without,
        "{with} and {without} without the wish"
    );
}

#[test]
fn the_parts_of_a_module_stay_together_and_the_main_part_stands_in_the_middle() {
    // Each small part has its net on a pin at another end of a long connector, which alone would draw them apart.
    let pins: Vec<_> = (0..4).map(|n| (0.0, 9.0 * f64::from(n) - 13.5, n + 1)).collect();
    let mut parts = vec![part("J1", (4.0, 32.0), &pins)];
    parts.extend((1..=4).map(|net| small(&format!("R{net}"), net, 10)));
    parts.push(part("U1", (6.0, 6.0), &[(0.0, 0.0, 2)]));
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 0, 3.0, 20.0);
    let spread = |board: &Board| {
        let places = [1, 4].map(|part| board.footprints[part].place.at);
        places[0].distance(places[1])
    };
    let off_middle = |board: &Board| board.footprints[5].place.at.distance(Point::mm(30.0, 20.0));
    let without = placed(&board, vec![]).1;
    let wishes = vec![wish(Need::Module(vec![1, 2, 3, 4])), wish(Need::Middle { part: 5 })];
    let with = placed(&board, wishes).1;
    assert!(spread(&with) < 8.0e6 && spread(&without) > spread(&with));
    assert!(off_middle(&with) < 8.0e6 && off_middle(&without) > off_middle(&with));
}

#[test]
fn what_hangs_on_a_pin_of_a_chip_in_a_circuit_leaves_its_other_pins_a_way_out() {
    let pins: Vec<_> = (0..19).map(|n| (0.5 * f64::from(n) - 4.5, -5.0, n + 1)).collect();
    let mut parts = vec![part("U1", (10.0, 11.0), &pins), small("C1", 1, 40)];
    // The signals go to a connector, and a resistor wants to be at the pin in their middle.
    let row: Vec<_> = (1..19).map(|n| (2.0 * f64::from(n) - 19.0, 0.0, n + 1)).collect();
    parts.extend([part("J1", (40.0, 3.0), &row), small("R1", 10, 41)]);
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 2, 30.0, 3.0);
    let at_pin = Need::Near {
        thing: Thing::Pad(PadRef { part: 3, pad: 0 }),
        to: PadRef { part: 0, pad: 9 },
        distance: 0,
    };
    let after = placed(&board, vec![wish(Need::Module(vec![0, 1])), wish(at_pin)]).1;
    let away = pad(&after, 3, 0).distance(pad(&after, 0, 9));
    assert!(away > 2.0e6, "{away}");
}
