//! Differential pairs that are routed as pairs, and what is said of them.

mod common;

use std::sync::Arc;

use common::{board, of, sketch, take};
use ecad_actions::{Draft, Matching};
use ecad_model::*;
use serde_json::json;

/// The small board with its nets 1 and 2 named as a pair, in the same order on both parts.
fn draft() -> Draft {
    let mut board = board();
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    let parts = Arc::make_mut(&mut board.footprints);
    let pads = &mut Arc::make_mut(&mut parts[1]).pads;
    for (pad, net) in pads.iter_mut().zip([1, 2, 3]) {
        pad.net = NetId(net);
    }
    for part in parts {
        for (pad, y) in Arc::make_mut(part).pads.iter_mut().zip([-0.6, 0.6, 3.0]) {
            pad.at.y = mm(y);
            pad.size = (mm(0.8), mm(0.8));
        }
    }
    Draft::new(of(board)).unwrap()
}

#[test]
fn nets_with_a_pair_gap_are_laid_side_by_side() {
    let mut draft = draft();
    let class = json!({ "class": "USB", "nets": ["D_P", "D_N"], "pair_track_mm": 0.3, "pair_gap_mm": 0.25 });
    take(&mut draft, "set_net_class", class).unwrap();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    let says = "D_P and D_N are laid as a pair of 0.3 mm with a 0.25 mm gap: ";
    assert!(done.said.contains(says), "{}", done.said);
    assert!(
        done.said.contains(" from U1 to U2, the halves 0 mm apart in length"),
        "{}",
        done.said
    );
    // The board says nothing of its layers, so there is no figure to give.
    assert!(!done.said.contains('Ω'), "{}", done.said);
    let tracks = draft.board().tracks.iter().filter(|track| track.net != NetId(3));
    assert!(tracks.clone().count() > 1 && tracks.clone().all(|track| track.width == mm(0.3)));
    draft.undo().unwrap();
    assert!(draft.board().tracks.is_empty(), "one step");

    let done = take(&mut draft, "route_nets", json!({ "pairs": false })).unwrap();
    assert!(!done.said.contains("pair"), "{}", done.said);
}

/// The middle pad has the two of the pair close on either side, and something behind it. The halves come together before
/// it, so nothing gets out between them.
#[test]
fn a_pair_that_walls_in_a_pad_is_laid_as_single_nets() {
    let mut board = draft().board().clone();
    let parts = Arc::make_mut(&mut board.footprints);
    for (pad, y) in Arc::make_mut(&mut parts[0]).pads.iter_mut().zip([-0.5, 0.5, 0.0]) {
        pad.at.y = mm(y);
        pad.size = (mm(1.2), mm(0.25));
        pad.shape = PadShape::Rect;
    }
    let behind = [(-9.0, -3.0), (-6.5, -3.0), (-6.5, 3.0), (-9.0, 3.0)];
    board.zones = Arc::new(vec![Arc::new(Zone {
        outline: vec![behind.map(sketch::at).to_vec()],
        layers: sketch::on(&[0, 1, 2, 3]),
        keepout: Some(Keepout {
            tracks: true,
            vias: true,
            ..Keepout::default()
        }),
        ..sketch::zone(0, 0, &[])
    })]);
    let mut draft = Draft::new(of(board)).unwrap();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(
        done.said.starts_with("Routed 3 connections"),
        "{} {:?}",
        done.said,
        done.left
    );
    let says = "D_P and D_N are laid as single nets: as a pair they wall in U1.";
    assert!(done.said.contains(says), "{}", done.said);
}

/// 0.25 mm is what the class asks of the pair, however much wider its other nets are.
#[test]
fn a_thin_pair_is_no_neck() {
    let mut draft = draft();
    let class = json!({ "class": "USB", "nets": ["D_P", "D_N"], "track_mm": 0.5, "pair_track_mm": 0.25,
        "pair_gap_mm": 0.15 });
    take(&mut draft, "set_net_class", class).unwrap();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(done.said.contains("as a pair of 0.25 mm"), "{}", done.said);
    assert!(
        !done.said.contains("arrower") && !done.said.contains("neck"),
        "{}",
        done.said
    );
    assert!(done.places.is_empty(), "{:?}", done.places);
}

/// V+ and V− are named like a pair and aren't one.
#[test]
fn names_that_say_nothing_of_a_fast_link_make_no_pair() {
    let mut board = draft().board().clone();
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("OUT_P".into(), "OUT_N".into());
    let mut draft = Draft::new(of(board)).unwrap();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(!done.said.contains("pair"), "{}", done.said);
}

#[test]
fn a_usb_pair_gets_a_class_and_is_laid_as_one() {
    let mut draft = draft();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    for says in [
        "D_P and D_N are laid as a pair of ",
        "New net classes for pairs: D_P and D_N in Fast pairs.",
    ] {
        assert!(done.said.contains(says), "{}", done.said);
    }
    let board = draft.board();
    let of = |net: usize| &*board.classes[board.nets[net].class as usize].name;
    assert_eq!([of(1), of(2)], ["Fast pairs"; 2]);
    assert!(
        board
            .net_settings
            .class("Fast pairs")
            .is_some_and(|class| class.values.pair_gap.is_some())
    );
    draft.undo().unwrap();
    assert!(
        draft.board().tracks.is_empty() && draft.board().net_settings.class("Fast pairs").is_none(),
        "one step"
    );
    let done = take(&mut draft, "route_nets", json!({ "pairs": false })).unwrap();
    assert!(!done.said.contains("pair"), "{}", done.said);
}

/// Half of a pair as wide as its impedance asks takes the place of a wide track for nothing.
#[test]
fn a_usb_pair_with_no_way_side_by_side_gets_usual_tracks() {
    let mut board = draft().board().clone();
    let wall = |(from, to): (f64, f64)| Zone {
        outline: vec![[(-1., from), (1., from), (1., to), (-1., to)].map(sketch::at).to_vec()],
        layers: sketch::on(&[0, 1, 2, 3]),
        keepout: Some(Keepout {
            tracks: true,
            vias: true,
            ..Keepout::default()
        }),
        ..sketch::zone(0, 0, &[])
    };
    // Two slots for one track each.
    let walls = [(-10., -2.4), (-2., 2.), (2.4, 10.)].map(wall);
    board.zones = Arc::new(walls.map(Arc::new).to_vec());
    let nets = Arc::make_mut(&mut board.nets);
    let names = [1, 2].map(|net: usize| nets[net].name.clone());
    let mut draft = Draft::new(of(board)).unwrap();
    let done = take(&mut draft, "route_nets", json!({ "nets": names })).unwrap();
    assert!(!done.said.contains("New net classes"), "{}", done.said);
    let board = draft.board();
    assert!(board.net_settings.class("Fast pairs").is_none());
    assert!(board.tracks.len() > 1, "{}", done.said);
    assert!(board.tracks.iter().all(|track| track.width == mm(0.2)));
}

#[test]
fn a_width_by_impedance_needs_a_stackup() {
    let mut draft = draft();
    let given = |ohms: f64| json!({ "class": "USB", "nets": ["D_P", "D_N"], "pair_ohm": ohms });
    let why = take(&mut draft, "set_net_class", given(90.0)).unwrap_err();
    assert!(why.contains("stackup"), "{why}");
    let why = take(&mut draft, "set_net_class", given(5.0)).unwrap_err();
    assert_eq!(why, "pair_ohm has to be a number from 10 to 300, and is 5.0.");
    let both = json!({ "class": "USB", "pair_ohm": 90, "pair_track_mm": 0.3 });
    let why = take(&mut draft, "set_net_class", both).unwrap_err();
    assert_eq!(why, "Give pair_ohm or pair_track_mm, not both.");
}

#[test]
fn a_pair_class_names_the_nets_that_are_no_pair() {
    let mut draft = draft();
    let other = draft.board().nets[3].name.clone();
    let class = json!({ "class": "USB", "nets": ["D_P", &*other], "pair_gap_mm": 0.25 });
    let done = take(&mut draft, "set_net_class", class).unwrap();
    let says = format!("Not half of a pair by name: {other}. ");
    assert!(done.said.contains(&says), "{}", done.said);
}

#[test]
fn both_halves_get_longer_together_among_other_nets() {
    let mut draft = draft();
    let class = json!({ "class": "USB", "nets": ["D_P", "D_N"], "pair_track_mm": 0.3, "pair_gap_mm": 0.25 });
    take(&mut draft, "set_net_class", class).unwrap();
    take(&mut draft, "route_nets", json!({})).unwrap();
    let lengths = |draft: &Draft| {
        let joined = ecad_connect::Connectivity::new(draft.board());
        let long = |net, mate: Option<u32>| Matching::length_of(draft.board(), &joined, NetId(net), mate.map(NetId));
        [long(1, Some(2)), long(2, Some(1)), long(3, None)]
    };
    let aim = lengths(&draft).into_iter().max().unwrap() + mm(3.0);
    let nets = json!({ "nets": ["D_P", "D_N", "3"], "length_mm": aim as f64 / 1e6 });
    let done = take(&mut draft, "match_lengths", nets).unwrap();
    let after = lengths(&draft);
    assert!(
        done.left.is_empty() && after.iter().all(|long| (long - aim).abs() <= mm(0.1)),
        "{} {:?} {after:?} {aim}",
        done.said,
        done.left
    );
}
