//! Nets that cross on a small board.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ecad_check::drc::Kind;
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_route::{Laid, Many, ManyOptions, Viewer, Watch, route_nets};

use crate::common::sketch::{self, at};
use crate::common::{self, BOTTOM, TOP};
use crate::{after, faults, few, routed};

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
pub fn area(layer: LayerId) -> Zone {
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

#[test]
fn nets_that_cross_are_all_joined_with_every_rule_kept() {
    let board = crossing();
    let many = routed(&board, &few());
    assert_eq!((many.wanted, many.open.len()), (5, 0));
    assert!(!many.laid.vias.is_empty());
    assert_eq!(faults(&after(&board, &many)), []);
}

#[test]
fn a_plain_go_joins_them_too_and_is_straightened_where_there_is_room() {
    let board = crossing();
    let plain = ManyOptions {
        is_plain: true,
        ..few()
    };
    let all = routed(&board, &plain);
    assert_eq!((all.open.len(), faults(&after(&board, &all))), (0, vec![]));
    let alone = |options| ManyOptions {
        nets: vec![NetId(2)],
        ..options
    };
    let slanted = |many: &Many| {
        let slant = |track: &Track| match track.shape {
            TrackShape::Line { start, end } => (start.x - end.x).abs().min((start.y - end.y).abs()),
            TrackShape::Arc(_) => 0,
        };
        many.laid.tracks.iter().map(slant).sum::<i64>()
    };
    let (tidy, plain) = (routed(&board, &alone(few())), routed(&board, &alone(plain)));
    assert!(slanted(&plain) <= slanted(&tidy));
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
    // It gives up after a while, on every computer after the same work.
    assert!(many.work < 100_000_000, "{}", many.work);
}

#[test]
fn once_the_time_is_up_the_best_so_far_is_laid_with_every_rule_kept() {
    let board = crossing();
    let within = |time, layers| routed(&board, &ManyOptions { time, layers, ..few() });
    let none = within(Some(Duration::ZERO), vec![TOP]);
    let (open, wanted) = (none.open.len(), none.wanted);
    assert!(none.is_out_of_time && open > 0 && open < wanted, "{open} of {wanted}");
    let faults = faults(&after(&board, &none));
    assert!(faults.iter().all(|kind| *kind == Kind::Unconnected), "{faults:?}");
    // With enough of it, it changes nothing.
    let hour = Duration::from_secs(3600);
    assert_eq!(within(Some(hour), Vec::new()), within(None, Vec::new()));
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
fn a_track_goes_over_a_plane_only_where_there_is_no_other_way() {
    const PLANE: LayerId = LayerId(1);
    let on_plane = |wall: f64| {
        let mut board = common::with_edge();
        Arc::make_mut(&mut board.layers)[PLANE.0 as usize].kind = LayerKind::Copper(CopperUse::Power);
        // Both have holes, so that the plane is reached without a via.
        let pad = |x| Pad {
            kind: PadKind::Through,
            drill: Some((mm(0.5), mm(0.5))),
            layers: [TOP, PLANE].into_iter().collect(),
            ..sketch::pad(1, (x, 0.0))
        };
        let wall = Pad {
            shape: PadShape::Rect,
            size: (mm(0.4), mm(wall)),
            ..sketch::pad(0, (0.0, 0.0))
        };
        let parts = [pad(-1.0), pad(1.0), wall].map(|pad| Arc::new(sketch::part((0.0, 0.0), vec![pad])));
        board.footprints = Arc::new(parts.to_vec());
        let options = ManyOptions {
            layers: vec![TOP, PLANE],
            ..few()
        };
        let many = routed(&board, &options);
        assert_eq!(many.open, []);
        assert_eq!(faults(&after(&board, &many)), []);
        many.laid.tracks.iter().any(|track| track.layer == PLANE)
    };
    assert!(!on_plane(7.0));
    assert!(on_plane(8.8));
}

#[test]
fn once_stopped_there_is_no_answer() {
    let stop = AtomicBool::new(true);
    let watch = Watch {
        stop: Some(&stop),
        ..Watch::default()
    };
    let board = crossing();
    assert_eq!(route_nets(&common::world(&board), &few(), watch), None);
}

#[test]
fn a_track_to_a_pad_beside_the_grid_has_no_stub_in_the_pad() {
    let mut board = common::with_edge();
    let pads = vec![sketch::pad(1, (-3.98, 0.03)), sketch::pad(1, (3.97, 1.02))];
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
    let many = routed(&board, &few());
    assert_eq!(faults(&after(&board, &many)), []);
    // A short piece elsewhere is the cut of a corner.
    let pads = [(-3.98, 0.03), (3.97, 1.02)].map(sketch::at);
    let ends = many.laid.tracks.iter().map(common::ends);
    let at_pads = ends.filter(|(a, b)| {
        pads.iter()
            .any(|pad| pad.distance(*a).min(pad.distance(*b)) < mm(0.5) as f64)
    });
    let lengths = at_pads.map(|(a, b)| a.distance(b));
    assert!(
        lengths.clone().all(|length| length > mm(0.2) as f64),
        "{:?}",
        lengths.collect::<Vec<_>>()
    );
}

#[test]
fn tracks_are_shown_while_they_are_laid_and_come_out_the_same() {
    let shown = Mutex::new(Vec::new());
    let show = |laid: Laid| shown.lock().unwrap().push(laid.tracks.len());
    let viewer = Viewer::new(Duration::ZERO, &show);
    let watch = Watch {
        viewer: Some(&viewer),
        ..Watch::default()
    };
    let board = crossing();
    let many = route_nets(&common::world(&board), &few(), watch).unwrap();
    assert_eq!(many, routed(&board, &few()));
    let shown = shown.into_inner().unwrap();
    // The first of the two nets is there before the other.
    assert!(shown.len() > 2 && shown[0] > 0 && shown[0] < shown[1], "{shown:?}");
}
