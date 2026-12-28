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
fn channels_are_alike() {
    let channel = |n: u32| {
        let net = |of: u32| 10 * n + of;
        [
            part(
                "U",
                (5.0, 5.0),
                &[(-2.0, 0.0, net(1)), (2.0, 0.0, net(2)), (0.0, 2.0, 90)],
            ),
            small("R", net(1), net(3)),
            small("C", net(2), net(3)),
        ]
    };
    let board = board((60.0, 40.0), (0..3).flat_map(channel).collect());
    let channels: Vec<Vec<u32>> = (0..3).map(|n| vec![3 * n, 3 * n + 1, 3 * n + 2]).collect();
    let (_, after) = placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    let shape = |channel: &Vec<u32>| {
        let first = after.footprints[channel[0] as usize].place;
        let of = |&part: &u32| {
            let place = after.footprints[part as usize].place;
            let turned = (place.angle - first.angle).rem_euclid(360.0);
            ((place.at - first.at).rotated(-first.angle), turned)
        };
        channel.iter().map(of).collect::<Vec<_>>()
    };
    let shapes: Vec<_> = channels.iter().map(shape).collect();
    assert_eq!(shapes[0], shapes[1]);
    assert_eq!(shapes[0], shapes[2]);
    let angles = [0, 3, 6].map(|part: usize| after.footprints[part].place.angle);
    assert_eq!((angles[0], angles[0]), (angles[1], angles[2]));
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
