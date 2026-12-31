//! The room between parts: how the free board is shared out, and what keeps others away besides a courtyard.

mod made;

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use ecad_rules::{Rules, shape::Strokes};
use made::*;

const FAB: LayerId = LayerId(5);
const SILK: LayerId = LayerId(6);

/// A board with layers for what is printed and drawn on the top as well.
fn with_drawings(size: (f64, f64), parts: Vec<Footprint>) -> Board {
    let mut board = board(size, parts);
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([layer("F.Fab", LayerKind::Fab), layer("F.SilkS", LayerKind::Silk)]);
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

fn gap(a: &Rect, b: &Rect) -> f64 {
    let x = (b.min.x - a.max.x).max(a.min.x - b.max.x);
    let y = (b.min.y - a.max.y).max(a.min.y - b.max.y);
    to_mm(x.max(y))
}

#[test]
fn parts_take_the_room_there_is() {
    let chain = |size| board(size, (0..12).map(|n| small(&format!("R{n}"), n + 1, n + 2)).collect());
    let least = |board: &Board| {
        let (_, after) = placed(board, vec![]);
        let boxes: Vec<Rect> = (0..12).map(|n| around(&after, n)).collect();
        let nearest = |n: usize| {
            let others = boxes.iter().enumerate().filter(|(m, _)| *m != n);
            others.map(|(_, r)| gap(&boxes[n], r)).fold(f64::MAX, f64::min)
        };
        let mut gaps: Vec<f64> = (0..12).map(nearest).collect();
        gaps.sort_by(f64::total_cmp);
        gaps[6]
    };
    let (roomy, full) = (least(&chain((40.0, 40.0))), least(&chain((10.0, 9.0))));
    assert!(roomy >= 0.8, "{roomy}");
    assert!(full < 0.5, "{full}");
}

/// Two circuits of two parts each, joined by one net.
#[test]
fn large_circuits_stand_further_apart_than_small_ones() {
    let between = |(width, height): (f64, f64)| {
        let one = |name: &str, a, b| part(name, (width, height), &[(-0.8, 0.0, a), (0.8, 0.0, b)]);
        let parts = vec![one("U1", 1, 2), one("C1", 1, 3), one("U2", 2, 4), one("C2", 4, 5)];
        let circuits = [vec![0, 1], vec![2, 3]].map(|parts| wish(Need::Module(parts)));
        let (_, after) = placed(&board((80.0, 80.0), parts), circuits.into());
        let whole = |a: usize| around(&after, a).union(around(&after, a + 1));
        gap(&whole(0), &whole(2))
    };
    let (small, large) = (between((3.0, 1.5)), between((9.0, 8.0)));
    assert!((0.8..2.5).contains(&small), "{small}");
    assert!((4.0..9.0).contains(&large), "{large}");
}

/// Forty nets pull the two together. The tracks and their vias need room to get away.
#[test]
fn two_parts_with_many_nets_leave_a_channel() {
    let pads: Vec<_> = (0..40).map(|n| (0.0, n as f64 * 0.25 - 5.0, n + 1)).collect();
    let pair = |size| board(size, ["U1", "J1"].map(|name| part(name, (4.0, 12.0), &pads)).into());
    let between = |board: &Board| {
        let (_, after) = placed(board, vec![]);
        gap(&around(&after, 0), &around(&after, 1))
    };
    let (roomy, full) = (between(&pair((40.0, 40.0))), between(&pair((10.0, 13.0))));
    assert!(roomy >= 1.5, "{roomy}");
    assert!((0.0..1.5).contains(&full), "{full}");
}

#[test]
fn a_part_that_is_wished_near_takes_no_room() {
    let board = pulled((40.0, 40.0));
    let near = Need::Near {
        thing: Thing::Part(1),
        to: PadRef { part: 0, pad: 0 },
        distance: 0,
    };
    // Light enough for the room to win if there were any.
    let near = Wish {
        need: near,
        weight: 1.0,
    };
    let (_, after) = placed(&board, vec![near]);
    let gap = gap(&around(&after, 0), &around(&after, 1));
    // Less than a step of the grid.
    assert!(gap < 0.5, "{gap}");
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

#[test]
fn the_room_for_the_head_of_a_screw_stays_free() {
    let mut board = pulled((30.0, 30.0));
    change(&mut board, 0, |f| {
        f.shapes.clear();
        f.pads[0].mask_margin = Some(mm(2.0));
    });
    let (_, after) = placed(&board, vec![]);
    let head = drawn(&after, (-2.2, -2.2), (2.2, 2.2));
    assert!((1..4).all(|n| !overlap(&head, &around(&after, n))), "{head:?}");
}

#[test]
fn a_mark_outside_its_courtyard_is_not_covered() {
    let mut board = pulled((30.0, 30.0));
    let marks = [
        ((-2.5, -5.5), (2.5, -3.5)),
        ((-2.5, 3.5), (2.5, 5.5)),
        ((-5.5, -2.5), (-3.5, 2.5)),
        ((3.5, -2.5), (5.5, 2.5)),
    ];
    change(&mut board, 0, |f| {
        let mark = |(a, b): ((f64, f64), (f64, f64))| Shape {
            fill: Fill::Solid,
            ..rect(Point::mm(a.0, a.1), Point::mm(b.0, b.1), SILK)
        };
        f.shapes.extend(marks.map(mark));
    });
    let (_, after) = placed(&board, vec![]);
    for (from, to) in marks {
        let mark = drawn(&after, from, to);
        assert!((1..4).all(|n| !overlap(&mark, &around(&after, n))), "{mark:?}");
    }
}

#[test]
fn nets_of_a_high_voltage_keep_their_distance() {
    let mut board = pulled((40.0, 40.0));
    board.custom_rules = Some(
        "(version 1)\n(rule mains (condition \"A.NetName == 'N1' && B.NetName == 'N9'\") (constraint clearance (min 5mm)))"
            .into(),
    );
    // Nothing but the rule keeps this one from the middle, as its wire leads there.
    let mut other = small("R3", 9, 2);
    other.place = board.footprints[1].place;
    Arc::make_mut(&mut board.footprints).push(Arc::new(other));
    let names = (0..=9).map(|n| Net {
        name: if n == 0 { "".into() } else { format!("N{n}").into() },
        class: 0,
    });
    board.nets = Arc::new(names.collect());
    let (_, after) = placed(&board, vec![]);
    let mains = pad(&after, 4, 0);
    for (part, at) in [(0, 0), (1, 0), (2, 0), (3, 0)] {
        let other = pad(&after, part, at);
        // Both pads are 0.4 mm wide.
        let gap = to_mm((mains.x - other.x).abs().max((mains.y - other.y).abs())) - 0.4;
        assert!(gap >= 5.0 - 1e-6, "part {part}: {gap}");
    }
}

#[test]
fn a_missed_limit_counts_when_layouts_are_compared() {
    let mut board = pulled((40.0, 40.0));
    for (n, x) in [(0, 10.0), (1, 20.0), (2, 28.0), (3, 34.0)] {
        put(&mut board, n, x, 20.0);
    }
    let score = |distance: f64| {
        let near = Need::Near {
            thing: Thing::Pad(PadRef { part: 1, pad: 0 }),
            to: PadRef { part: 0, pad: 0 },
            distance: mm(distance),
        };
        measure(&rules(&board), &[wish(near)]).unwrap().score
    };
    // The pads are 9.2 mm apart, and the weight is 5.
    assert!(score(9.1) > score(9.3) + 100.0);
}

#[test]
fn parts_stay_off_the_texts_of_the_board() {
    // The first part leaves only the room below it, and there is a text in the best of that.
    let mut board = pulled((8.0, 24.0));
    put(&mut board, 0, 4.0, 4.0);
    change(&mut board, 0, |f| f.locked = true);
    Arc::make_mut(&mut board.texts).push(mains());
    let rules = Rules::new(&board, &DesignSettings::default(), one_line);
    let request = Request {
        tries: 4,
        ..Request::new(&rules)
    };
    let layout = place(&request, &Progress::default()).unwrap().remove(0);
    let after = layout.command().on(&board).unwrap().board;
    // A courtyard reaches 0.25 mm past its part, so that much of it hides nothing.
    let text = Rect::around([Point::mm(1.75, 9.25), Point::mm(6.25, 9.75)]);
    for n in 0..4 {
        assert!(
            !overlap(&text, &around(&after, n)),
            "part {n} is on the text: {:?}",
            around(&after, n)
        );
    }
}

#[test]
fn a_marking_is_in_nobodys_way() {
    let mut board = pulled((8.0, 24.0));
    put(&mut board, 0, 4.0, 9.5);
    let score = |board: &Board| {
        let rules = Rules::new(board, &DesignSettings::default(), one_line);
        measure(&rules, &[]).unwrap().score
    };
    let bare = score(&board);
    Arc::make_mut(&mut board.texts).push(mains());
    assert!(score(&board) > bare);
    Arc::make_mut(&mut board.markings).insert(7, ecad_model::MARKING_TAG << 80);
    assert_eq!(score(&board), bare);
}

/// A text of the board at (4, 9.5).
fn mains() -> Text {
    Text {
        text: "Mains".into(),
        at: Point::mm(4.0, 9.5),
        angle: 0.0,
        style: TextStyle {
            size: (mm(1.0), mm(1.0)),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::default(),
            v: VAlign::default(),
            face: None,
        },
        room: None,
        layer: SILK,
        knockout: false,
        outlines: None,
        visible: true,
        src: Some(7),
    }
}

/// One line as long as the text.
fn one_line(_: &Board, text: &Text, _: Option<&Footprint>) -> Strokes {
    Strokes {
        lines: vec![vec![text.at - Point::mm(2.0, 0.0), text.at + Point::mm(2.0, 0.0)]],
        width: mm(1.0),
    }
}

#[test]
fn parts_without_a_courtyard_overlap_too() {
    let mut parts = vec![small("R1", 1, 2), small("R2", 1, 2)];
    parts.iter_mut().for_each(|part| part.shapes.clear());
    let mut board = board((20.0, 20.0), parts);
    let found = |board: &Board| clashes(&rules(board), |_| true);
    put(&mut board, 0, 5.0, 5.0);
    put(&mut board, 1, 5.5, 5.2);
    assert_eq!(found(&board), [(0, Some(1))]);
    put(&mut board, 1, 9.0, 5.0);
    assert_eq!(found(&board), []);
}
