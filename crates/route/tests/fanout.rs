//! Fanning out a small grid of balls: which way the vias go, vias in pads, which pads are taken, and escapes that
//! the design rule check finds nothing wrong with.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_model::*;
use ecad_route::fanout::{Fanout, NotFanned};
use ecad_route::{Direction, FanoutOptions, Pattern, fan_out};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// Four by four balls 1.27 mm apart round the origin, each on its own net, which a pad near the edge shares.
fn bga() -> Board {
    let mut board = common::with_edge();
    board.nets = sketch::board(4, 16).nets;
    let mut balls = Vec::new();
    for row in 0..4 {
        for column in 0..4 {
            let place = ((column as f64 - 1.5) * 1.27, (row as f64 - 1.5) * 1.27);
            balls.push(Pad {
                number: format!("{}{}", ["A", "B", "C", "D"][row], column + 1).into(),
                size: (mm(0.5), mm(0.5)),
                ..sketch::pad((row * 4 + column + 1) as u32, place)
            });
        }
    }
    let partners = (1..=16).map(|net| Pad {
        size: (mm(0.2), mm(0.2)),
        ..sketch::pad(net, (-4.0 + 0.5 * f64::from(net - 1), 4.0))
    });
    board.footprints = Arc::new(vec![
        Arc::new(sketch::part((0.0, 0.0), balls)),
        Arc::new(sketch::part((0.0, 0.0), partners.collect())),
    ]);
    board
}

fn options(board: &Board) -> FanoutOptions {
    FanoutOptions {
        pads: Vec::new(),
        direction: Direction::Outward,
        pattern: Pattern::DogBone,
        via: board.through_span().unwrap(),
        size: None,
        escape: Vec::new(),
    }
}

fn rules(board: &Board) -> Rules {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    Rules::new(board, &DesignSettings::default(), none)
}

fn fanned(board: &Board, options: &FanoutOptions) -> Fanout {
    fan_out(&common::world(board), 0, options).unwrap()
}

/// Each via's side of its pad, against the pad's side of the middle of the part.
fn sides(board: &Board, fanout: &Fanout) -> Vec<((i64, i64), (i64, i64))> {
    let balls = &board.footprints[0].pads;
    let pads = fanout
        .pads
        .iter()
        .filter_map(|pad| Some((pad, pad.outcome.as_ref().ok()?)));
    let pads = pads.map(|(pad, fanned)| {
        let ball = balls.iter().find(|ball| ball.number == pad.number).unwrap().at;
        let away = fanned.via - ball;
        ((away.x.signum(), away.y.signum()), (ball.x.signum(), ball.y.signum()))
    });
    pads.collect()
}

#[test]
fn vias_go_out_of_their_quarter_or_into_it() {
    let board = bga();
    let outward = fanned(&board, &options(&board));
    assert_eq!(outward.fanned(), 16);
    assert!(sides(&board, &outward).iter().all(|(via, pad)| via == pad));
    let inward = fanned(
        &board,
        &FanoutOptions {
            direction: Direction::Inward,
            ..options(&board)
        },
    );
    // Balls either side of a middle line point at the same place, so one of each two falls back to another corner.
    let inward_sides = sides(&board, &inward);
    let going_in = inward_sides
        .iter()
        .filter(|(via, pad)| (-via.0, -via.1) == *pad)
        .count();
    assert_eq!((inward.fanned(), going_in), (13, 9));
}

#[test]
fn a_via_goes_in_the_pad_only_where_the_board_allows_it() {
    let mut board = bga();
    let in_pad = FanoutOptions {
        pattern: Pattern::InPad,
        ..options(&board)
    };
    let allowed = fanned(&board, &in_pad);
    assert!(allowed.laid.tracks.is_empty());
    assert!(allowed.pads.iter().all(|pad| matches!(&pad.outcome, Ok(f) if f.in_pad)));
    Arc::make_mut(&mut board.via_rules).in_pad = ViaInPad::Refused;
    let refused = fanned(&board, &in_pad);
    assert_eq!(refused.fanned(), 16);
    assert!(
        refused
            .pads
            .iter()
            .all(|pad| matches!(&pad.outcome, Ok(f) if !f.in_pad))
    );
}

#[test]
fn only_the_pads_asked_for_and_not_those_joined_already() {
    let mut board = bga();
    let ball = board.footprints[0].pads[1].at;
    board.tracks = Arc::new(vec![sketch::track(2, 0, (0.0, 0.0), (0.0, 0.0))]);
    Arc::make_mut(&mut board.tracks)[0].shape = TrackShape::Line {
        start: ball,
        end: ball + at((0.0, -0.3)),
    };
    let fanout = fanned(
        &board,
        &FanoutOptions {
            pads: vec!["A1".into(), "A2".into()],
            ..options(&board)
        },
    );
    let outcomes: Vec<_> = fanout
        .pads
        .iter()
        .map(|pad| (pad.number.as_ref(), pad.outcome.err()))
        .collect();
    assert_eq!(outcomes, vec![("A1", None), ("A2", Some(NotFanned::Joined))]);
}

#[test]
fn escapes_keep_every_rule_and_land_as_one_step() {
    let board = bga();
    let fanout = fanned(
        &board,
        &FanoutOptions {
            escape: vec![LayerId(1), LayerId(2)],
            ..options(&board)
        },
    );
    assert_eq!(fanout.fanned(), 16);
    assert!(fanout.escaped() >= 12, "only {} escaped", fanout.escaped());
    let after = fanout.command().unwrap().on(&board).unwrap().board;
    let checked = Checked::new(rules(&after), &Progress::default()).unwrap();
    let waiting = [Kind::DanglingTrack, Kind::DanglingVia, Kind::Unconnected];
    let is_new = |f: &ecad_check::drc::Finding| {
        f.items
            .iter()
            .any(|item| matches!(item, ecad_rules::ItemId::Track(_) | ecad_rules::ItemId::Via(_)))
    };
    let findings = checked.findings().into_iter();
    let wrong: Vec<_> = findings.filter(|f| is_new(f) && !waiting.contains(&f.kind)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
