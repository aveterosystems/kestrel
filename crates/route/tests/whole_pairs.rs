//! Differential pairs laid from part to part with nobody at the pointer.

mod common;

use std::sync::Arc;

use common::sketch::{line, on, pad, part};
use common::*;
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_connect::{Connectivity, ItemId};
use ecad_edit::{Command, Laying, New};
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{Rules, shape::Strokes};

const PAIR: [NetId; 2] = [NetId(1), NetId(2)];

/// A connector with two pads for each half of a pair, in turn and 0.5 mm apart as those of USB-C, and a protection
/// device 20 mm to the right with a pad between the halves. The pair is 0.4 mm wide with a gap of 0.2 mm, which is
/// more than there is room for between the pads.
fn board_with_pair() -> Board {
    let slim = |number: &str, net, y| Pad {
        number: number.into(),
        shape: PadShape::Rect,
        size: (mm(1.0), mm(0.3)),
        ..pad(net, (0.0, y))
    };
    let wide = |number: &str, net, y| Pad {
        number: number.into(),
        shape: PadShape::Rect,
        size: (mm(1.3), mm(0.6)),
        ..pad(net, (0.0, y))
    };
    let mut board = board();
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    let class = &mut Arc::make_mut(&mut board.classes)[0];
    (class.pair_width, class.pair_gap) = (Some(mm(0.4)), Some(mm(0.2)));
    let connector = vec![
        slim("B7", 2, -0.75),
        slim("A6", 1, -0.25),
        slim("A7", 2, 0.25),
        slim("B6", 1, 0.75),
    ];
    let device = vec![wide("1", 1, -0.95), wide("2", 3, 0.0), wide("3", 2, 0.95)];
    board.footprints = Arc::new(vec![
        Arc::new(part((0.0, 0.0), connector)),
        Arc::new(part((20.0, 0.0), device)),
    ]);
    board
}

fn after(board: &Board, whole: &WholePair) -> Board {
    let tracks = whole.laid.tracks.iter().cloned().map(New::Track);
    let vias = whole.laid.vias.iter().cloned().map(New::Via);
    let command = Command::Route {
        what: Laying::Pair,
        remove: Vec::new(),
        add: tracks.chain(vias).collect(),
    };
    command.on(board).unwrap().board
}

fn joins_both_parts(board: &Board, net: NetId) -> bool {
    let joined = Connectivity::new(board);
    let parts = |items: Vec<ItemId>| {
        let is_on = |part: usize| {
            items
                .iter()
                .any(|item| matches!(item, ItemId::Pad { footprint, .. } if *footprint == part))
        };
        is_on(0) && is_on(1)
    };
    joined.clusters(net).any(parts)
}

/// Clearances that aren't kept and nets that touch, as the design rule check finds them.
fn findings(board: &Board) -> Vec<Kind> {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let rules = Rules::new(board, &DesignSettings::default(), none);
    let checked = Checked::new(rules, &Progress::default()).unwrap();
    let kinds = checked.findings().into_iter().map(|finding| finding.kind);
    kinds
        .filter(|kind| matches!(kind, Kind::Clearance | Kind::Short))
        .collect()
}

#[test]
fn a_pair_is_narrow_only_between_pads_that_leave_no_room() {
    let board = board_with_pair();
    let world = world(&board);
    let whole = route_pair(&world, PAIR, &[], Watch::default());
    assert!(whole.apart.is_empty());
    let [stretch] = &whole.stretches[..] else {
        panic!("{:?}", whole.stretches)
    };
    assert_eq!(
        (stretch.parts, stretch.width, stretch.gap, stretch.vias),
        ([0, 1], mm(0.4), mm(0.2), 0)
    );
    let after = after(&board, &whole);
    assert!(PAIR.iter().all(|net| joins_both_parts(&after, *net)));
    for net in PAIR {
        let long = |is_wide: bool| {
            let of = after.tracks.iter().filter(|track| track.net == net);
            let of = of.filter(|track| (track.width == mm(0.4)) == is_wide);
            of.map(|track| ends(track).0.distance(ends(track).1)).sum::<f64>()
        };
        assert!(
            long(true) > 17e6 && long(false) < 2.5e6,
            "{} {}",
            long(true),
            long(false)
        );
    }
    assert_eq!(findings(&after), []);
}

#[test]
fn what_is_joined_is_left_alone_and_what_has_no_way_is_named() {
    let board = board_with_pair();
    let whole = route_pair(&world(&board), PAIR, &[], Watch::default());
    let after = after(&board, &whole);
    let again = route_pair(&world(&after), PAIR, &[], Watch::default());
    assert_eq!(again, WholePair::default());

    // A wall of pads of another net on both layers.
    let mut walled = board;
    let corners = [(-5.0, -10.0), (25.0, -10.0), (25.0, 10.0), (-5.0, 10.0), (-5.0, -10.0)];
    let side = |ends: &[(f64, f64)]| line(EDGE, 0, ends[0], ends[1]);
    walled.shapes = corners.windows(2).map(side).collect::<Vec<_>>().into();
    let block = Pad {
        shape: PadShape::Rect,
        size: (mm(1.0), mm(19.0)),
        layers: on(&[0, 1, 2, 3]),
        ..pad(3, (10.0, 0.0))
    };
    Arc::make_mut(&mut walled.footprints).push(Arc::new(part((0.0, 0.0), vec![block])));
    let none = route_pair(&world(&walled), PAIR, &[], Watch::default());
    assert_eq!(none.apart, [[0, 1]]);
    assert!(none.laid.tracks.is_empty() && none.laid.vias.is_empty());
}
