use std::sync::Arc;

use ecad_model::{Side, mm};

use super::*;
use crate::circuit::sketch::board;
use crate::{Kind, Origin, Sure};

/// U1 at the origin with its pins at 0, 1 and 2 mm, C1 10 mm below it and R1 20 mm.
fn placed() -> Board {
    board(
        "U1 lib:chip | VDD=VCC! IN=A GND=GND
         C1 lib:c 100n | 1=VCC 2=GND
         R1 lib:r 10k | 1=A 2=B",
    )
}

fn pin(part: &str, number: &str) -> PinName {
    PinName {
        part: format!("id-{part}").into(),
        number: number.into(),
    }
}

fn id(part: &str) -> Arc<str> {
    format!("id-{part}").into()
}

fn judged(board: &Board, ask: Ask) -> Judgement {
    let need = Need {
        kind: Kind::Other,
        ask,
        reason: String::new(),
        sure: Sure::Certain,
        origin: Origin::User,
    };
    judge(board, &[need]).remove(0)
}

#[test]
fn a_part_is_measured_from_its_pad_on_the_net() {
    let near = |what, number: &str, limit| Ask::Near {
        what,
        to: pin("U1", number),
        limit,
        weight: 1.0,
    };
    let board = placed();
    // Pads of 0.5 mm that stand 10 mm apart.
    let met = |limit: f64| judged(&board, near(Spot::Part(id("C1")), "1", Some(mm(limit))));
    assert_eq!(met(9.5).measured, Measured::Gap(9.5e6));
    assert_eq!((met(9.5).met, met(9.4).met), (Some(true), Some(false)));
    // The other pad is as far from the ground pin, which is one further along.
    let ground = judged(&board, near(Spot::Pin(pin("C1", "1")), "3", None));
    let Measured::Gap(gap) = ground.measured else { panic!() };
    assert!((gap - 1.5e6f64.hypot(9.5e6)).abs() < 1.0 && ground.met.is_none());
    let gone = judged(&board, near(Spot::Part(id("C9")), "1", None));
    assert_eq!((gone.measured, gone.met), (Measured::Missing, Some(false)));
    assert_eq!(
        judged(&board, near(Spot::Part(id("C1")), "9", None)).measured,
        Measured::Missing
    );
}

#[test]
fn a_loop_has_the_area_between_its_pads() {
    // 1 mm wide and 10 mm high, whichever way round it is told.
    for order in [
        [("C1", "1"), ("U1", "1"), ("U1", "2"), ("C1", "2")],
        [("C1", "1"), ("U1", "2"), ("U1", "1"), ("C1", "2")],
    ] {
        let pads = order.map(|(part, number)| pin(part, number)).to_vec();
        let Measured::Loop { area, length } = judged(&placed(), Ask::Loop { pads }).measured else {
            panic!()
        };
        assert!((area - 10.0).abs() < 1e-9, "{area}");
        assert!(length >= 22e6 - 1.0, "{length}");
    }
}

#[test]
fn pads_stand_in_their_order_or_not() {
    let order = |pads: &[(&str, &str)]| {
        let pads = pads.iter().map(|(part, number)| pin(part, number)).collect();
        judged(&placed(), Ask::Order { pads })
    };
    let straight = order(&[("U1", "1"), ("C1", "1"), ("R1", "1")]);
    assert_eq!(straight.met, Some(true));
    assert_eq!(
        straight.measured,
        Measured::Order {
            in_order: true,
            detour: 0.0
        }
    );
    // Past the last one and back.
    let back = order(&[("U1", "1"), ("R1", "1"), ("C1", "1")]);
    assert_eq!(back.met, Some(false));
    assert_eq!(
        back.measured,
        Measured::Order {
            in_order: false,
            detour: 20e6
        }
    );
}

#[test]
fn groups_sides_and_distances() {
    let mut board = placed();
    let together = Ask::Together {
        parts: vec![id("U1"), id("C1"), id("R1")],
    };
    assert_eq!(judged(&board, together).measured, Measured::Gap(19.5e6));
    let apart = |from: Option<&str>, least| Ask::Apart {
        part: id("R1"),
        from: from.map(id),
        least: mm(least),
    };
    assert_eq!(judged(&board, apart(Some("U1"), 19.5)).met, Some(true));
    // C1 is closer than that.
    let all = judged(&board, apart(None, 19.5));
    assert_eq!((all.measured, all.met), (Measured::Gap(9.5e6), Some(false)));
    let edge = Ask::Edge { part: id("R1") };
    assert_eq!(judged(&board, edge).measured, Measured::Missing);
    let side = Ask::SameSide {
        parts: vec![id("U1"), id("C1")],
    };
    assert_eq!(judged(&board, side.clone()).met, Some(true));
    let mut parts = (*board.footprints).clone();
    Arc::make_mut(&mut parts[1]).side = Side::Bottom;
    board.footprints = Arc::new(parts);
    assert_eq!(judged(&board, side).met, Some(false));
}

#[test]
fn parts_are_inside_their_area_or_as_far_out_as_the_furthest() {
    // The pads of C1 and R1 are 0.5 mm wide and reach from 9.75 mm to 21.25 mm down.
    let within = |bottom: f64, firm| Ask::Within {
        parts: vec![id("C1"), id("R1")],
        area: Rect::around([Point::mm(-5.0, 5.0), Point::mm(5.0, bottom)]),
        firm,
    };
    let of = |ask| {
        let judged = judged(&placed(), ask);
        (judged.measured, judged.met)
    };
    assert_eq!(of(within(30.0, true)), (Measured::Outside(0.0), Some(true)));
    let (Measured::Outside(out), met) = of(within(20.0, true)) else {
        panic!()
    };
    assert!((0.2e6..2.0e6).contains(&out) && met == Some(false), "{out}");
    // They may go elsewhere, so that is no fault.
    assert_eq!(of(within(20.0, false)), (Measured::Outside(out), None));
}
