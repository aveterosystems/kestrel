//! Nets that are made as long as each other.

mod common;

use std::sync::Arc;

use common::{board, of, sketch, take};
use ecad_actions::Draft;
use ecad_connect::Connectivity;
use ecad_model::*;
use serde_json::json;

/// The small board with its three nets routed: 1 and 3 with a jog, and 2 straight.
fn routed() -> Draft {
    let mut draft = Draft::new(of(board())).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();
    draft
}

fn length(draft: &Draft, net: u32) -> Nm {
    Connectivity::new(draft.board()).length_of(NetId(net)).total()
}

#[test]
fn nets_get_as_long_as_the_longest_of_them() {
    let mut draft = routed();
    let before = [1, 2, 3].map(|net| length(&draft, net));
    let longest = *before.iter().max().unwrap();
    assert!(longest - before.iter().min().unwrap() > mm(1.0), "{before:?}");
    let done = take(
        &mut draft,
        "match_lengths",
        json!({ "nets": ["1", "2", "3"], "within_mm": 0.05 }),
    )
    .unwrap();
    let after = [1, 2, 3].map(|net| length(&draft, net));
    assert!(done.left.is_empty(), "{:?}", done.left);
    assert!(
        after.iter().all(|long| (long - longest).abs() <= mm(0.05)),
        "{after:?} {longest}"
    );
    assert_eq!(Connectivity::new(draft.board()).nets_to_route([1, 2, 3].map(NetId)), []);
    // Again there is nothing to do.
    let again = take(&mut draft, "match_lengths", json!({ "nets": ["1", "2", "3"] })).unwrap();
    assert!(again.said.contains("no bends needed"), "{}", again.said);
    draft.undo().unwrap();
    assert_eq!([1, 2, 3].map(|net| length(&draft, net)), before, "one step");
}

#[test]
fn a_length_that_can_t_be_had_is_said() {
    let mut draft = routed();
    let refused = |draft: &mut Draft, given| take(draft, "match_lengths", given).unwrap_err();
    let why = refused(&mut draft, json!({ "nets": ["2"], "length_mm": 5 }));
    assert!(why.ends_with("longer than that: route it a shorter way."), "{why}");
    let why = refused(&mut draft, json!({ "nets": ["2"] }));
    assert_eq!(why, "Give several nets to match, or a length.");
    take(&mut draft, "unroute", json!({ "nets": ["2"] })).unwrap();
    let why = refused(&mut draft, json!({ "nets": ["1", "2"] }));
    assert_eq!(why, "Route 2 first.");
}

#[test]
fn the_halves_of_a_pair_are_matched_from_part_to_part() {
    let mut start = board();
    let nets = Arc::make_mut(&mut start.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    // Both go straight across but for a jog of the one.
    let across = [
        ((-6., -3.), (6., -3.)),
        ((-6., 0.), (0., 0.)),
        ((0., 0.), (0., 1.5)),
        ((0., 1.5), (6., 1.5)),
        ((6., 1.5), (6., 0.)),
    ];
    let tracks = across
        .iter()
        .enumerate()
        .map(|(n, (from, to))| sketch::track(if n == 0 { 1 } else { 2 }, 0, *from, *to));
    start.tracks = Arc::new(tracks.collect());
    let parts = Arc::make_mut(&mut start.footprints);
    let pads = &mut Arc::make_mut(&mut parts[1]).pads;
    for (pad, net) in pads.iter_mut().zip([1, 2, 3]) {
        pad.net = NetId(net);
    }
    let mut draft = Draft::new(of(start)).unwrap();
    let done = take(&mut draft, "match_lengths", json!({ "nets": ["D_P", "D_N"] })).unwrap();
    assert!(
        (length(&draft, 1) - length(&draft, 2)).abs() <= mm(0.1),
        "{}",
        done.said
    );
}

#[test]
fn a_track_that_another_meets_part_way_stays_joined() {
    // Net 1 goes straight on past branches of its own on the left half, and net 2 is longer.
    let mut start = board();
    let parts = Arc::make_mut(&mut start.footprints);
    let pads = &mut Arc::make_mut(&mut parts[1]).pads;
    for (pad, net) in pads.iter_mut().zip([1, 2, 3]) {
        pad.net = NetId(net);
    }
    let tracks = [
        (1, (-6., -3.), (6., -3.)),
        (2, (-6., 0.), (-6., 1.5)),
        (2, (-6., 1.5), (6., 1.5)),
        (2, (6., 1.5), (6., 0.)),
    ];
    let tracks = tracks.map(|(net, from, to)| sketch::track(net, 0, from, to));
    let branches = (0..16).map(|n| -5.4 + 0.4 * f64::from(n));
    let branches = branches.map(|x| sketch::track(1, 0, (x, -3.), (x, -3.6)));
    start.tracks = Arc::new(tracks.into_iter().chain(branches).collect());
    let mut draft = Draft::new(of(start)).unwrap();
    let branch = |draft: &Draft| {
        let joined = Connectivity::new(draft.board());
        joined.clusters(NetId(1)).count()
    };
    assert_eq!(branch(&draft), 1);
    let done = take(
        &mut draft,
        "match_lengths",
        json!({ "nets": ["1", "2"], "length_mm": 25 }),
    )
    .unwrap();
    assert!(done.left.is_empty(), "{done:?}");
    assert_eq!(branch(&draft), 1, "{}", done.said);
}
