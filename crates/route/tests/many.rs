//! Routing several nets together: nets that cross, chosen nets and layers, areas, what cannot be joined, and stopping.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::sketch::{self, at};
use common::{BOTTOM, TOP};
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::{Many, ManyOptions, Watch, route_nets};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// Pads on the first layer at both sides of the board, those on the right in the other order, so that all nets cross.
fn crossing() -> Board {
    let mut board = common::with_edge();
    let small = |net, place| Pad {
        size: (mm(0.6), mm(0.6)),
        ..sketch::pad(net, place)
    };
    let left = (1..=5).map(|net| small(net, (-4.0, f64::from(net) * 1.5 - 4.5)));
    let right = (1..=5).map(|net| small(net, (4.0, 4.5 - f64::from(net) * 1.5)));
    board.footprints = Arc::new(vec![
        Arc::new(sketch::part((0.0, 0.0), left.collect())),
        Arc::new(sketch::part((0.0, 0.0), right.collect())),
    ]);
    board
}

/// An area of the first net over the whole board, not filled yet.
fn area(layer: LayerId) -> Zone {
    let square = [(-4.4, -4.4), (4.4, -4.4), (4.4, 4.4), (-4.4, 4.4)];
    Zone {
        outline: vec![square.map(at).to_vec()],
        clearance: mm(0.2),
        min_width: mm(0.2),
        spoke_gap: mm(0.2),
        spoke_width: mm(0.25),
        ..sketch::zone(1, layer.0, &[])
    }
}

/// Few goes find an answer on boards this small, and sooner.
fn few() -> ManyOptions {
    ManyOptions {
        tries: 2,
        ..ManyOptions::default()
    }
}

fn routed(board: &Board, options: &ManyOptions) -> Many {
    route_nets(&common::world(board), options, Watch::default()).unwrap()
}

/// The board with all of it laid as one step, and its areas filled again.
fn after(board: &Board, many: &Many) -> Board {
    let mut history = ecad_edit::History::new(board.clone());
    history.apply(&many.command().unwrap()).unwrap();
    let mut board = history.board().clone();
    let filled = ecad_fill::fill(rules(&board), &Default::default()).unwrap();
    for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
        Arc::make_mut(zone).fills = filled.fills(ecad_rules::ItemId::Zone(n as u32));
    }
    board
}

fn rules(board: &Board) -> Rules {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    Rules::new(board, &DesignSettings::default(), none)
}

/// What the design rule check finds in the copper, but for parts without a courtyard and the like.
fn faults(board: &Board) -> Vec<Kind> {
    let checked = Checked::new(rules(board), &Progress::default()).unwrap();
    let of_copper = [
        Kind::Clearance,
        Kind::Short,
        Kind::TracksCrossing,
        Kind::Unconnected,
        Kind::EdgeClearance,
        Kind::HoleClearance,
        Kind::HoleToHole,
        Kind::DanglingTrack,
        Kind::DanglingVia,
        Kind::TrackWidth,
    ];
    let kinds = checked.findings().into_iter().map(|finding| finding.kind);
    kinds.filter(|kind| of_copper.contains(kind)).collect()
}

#[test]
fn nets_that_cross_are_all_joined_with_every_rule_kept() {
    let board = crossing();
    let many = routed(&board, &few());
    assert_eq!((many.wanted, many.open.len()), (5, 0));
    assert!(!many.laid.vias.is_empty());
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn the_answer_is_the_same_each_time() {
    let board = crossing();
    let first = routed(&board, &few());
    assert_eq!(first, routed(&board, &few()));
}

#[test]
fn only_the_chosen_nets_are_routed_and_the_others_may_still_be_joined() {
    let board = crossing();
    let options = ManyOptions {
        nets: vec![NetId(2)],
        ..few()
    };
    let many = routed(&board, &options);
    assert_eq!((many.wanted, many.open.len()), (1, 0));
    assert!(many.laid.tracks.iter().all(|track| track.net == NetId(2)));
    // Alone it needs no other layer, and goes round no more than it has to.
    assert!(many.laid.vias.is_empty());
    let rest = routed(&after(&board, &many), &few());
    assert_eq!((rest.wanted, rest.open.len()), (4, 0));
}

#[test]
fn what_one_layer_has_no_room_for_is_told_with_both_ends() {
    let board = crossing();
    let options = ManyOptions {
        layers: vec![TOP],
        ..few()
    };
    let many = routed(&board, &options);
    assert!(many.laid.vias.is_empty());
    assert!(many.laid.tracks.iter().all(|track| track.layer == TOP));
    // On one layer nets in the opposite order can only pass each other round the ends of the rows.
    assert!(!many.open.is_empty());
    let joined = Connectivity::new(&after(&board, &many));
    for open in &many.open {
        assert!(!joined.cluster_of(open.from[0]).contains(&open.to[0]));
    }
}

#[test]
fn a_net_with_an_area_goes_down_into_it_beside_its_pads() {
    let mut board = crossing();
    board.zones = Arc::new(vec![Arc::new(area(BOTTOM))]);
    let options = ManyOptions {
        nets: vec![NetId(1)],
        ..few()
    };
    let many = routed(&board, &options);
    assert_eq!((many.wanted, many.open.len()), (1, 0));
    assert_eq!(many.laid.vias.len(), 2);
    assert!(many.size().0 < mm(4.0), "{} nm", many.size().0);
    // The holes stay out of the pads, where they would draw the solder away.
    for via in &many.laid.vias {
        let far = [(-4.0, -3.0), (4.0, 3.0)].map(|pad| {
            let by = at(pad) - via.at;
            by.x.abs().max(by.y.abs())
        });
        assert!(far.iter().all(|&far| far >= mm(0.3 + 0.15)), "{far:?}");
    }
    assert_eq!(
        faults(&after(&board, &many))
            .iter()
            .filter(|kind| **kind != Kind::Unconnected)
            .count(),
        0
    );
}

#[test]
fn an_area_that_other_nets_cut_through_is_joined_again() {
    let mut board = crossing();
    board.zones = Arc::new(vec![Arc::new(area(TOP))]);
    let many = routed(&board, &few());
    assert_eq!(many.open, []);
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn once_stopped_there_is_no_answer() {
    let stop = AtomicBool::new(true);
    let watch = Watch {
        stop: Some(&stop),
        progress: None,
    };
    let board = crossing();
    assert_eq!(route_nets(&common::world(&board), &few(), watch), None);
}
