//! Clicks: corners, layers, widths, and arriving.

mod common;

use std::sync::Arc;

use common::sketch::{at, on, pad, track, via};
use common::*;
use ecad_edit::{Command, New};
use ecad_model::*;
use ecad_route::*;

#[test]
fn a_click_fixes_the_head_and_the_route_goes_on_from_there() {
    let mut route = start(&board(), (0.0, 0.0));
    assert_eq!(route.fix(), Fixed::Nothing);
    route.move_to(at((5.0, 0.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    route.move_to(at((8.0, 3.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    let preview = route.move_to(at((8.0, 6.0)));
    assert_eq!(
        through(&preview.fixed.tracks),
        places(&[(0.0, 0.0), (5.0, 0.0), (8.0, 3.0)])
    );
    assert_eq!(through(&preview.head.tracks), places(&[(8.0, 3.0), (8.0, 6.0)]));
}

#[test]
fn a_click_on_a_straight_way_leaves_no_corner() {
    let mut route = start(&board(), (0.0, 0.0));
    for x in [2.0, 5.0, 9.0] {
        route.move_to(at((x, 0.0)));
        route.fix();
    }
    assert_eq!(
        through(&route.preview().fixed.tracks),
        places(&[(0.0, 0.0), (9.0, 0.0)])
    );
}

#[test]
fn going_back_over_what_is_fixed_takes_the_needless_part_away() {
    let mut route = start(&board(), (0.0, 0.0));
    for to in [(9.0, 0.0), (5.0, 0.0), (5.0, 4.0)] {
        route.move_to(at(to));
        route.fix();
    }
    assert_eq!(
        through(&route.preview().fixed.tracks),
        places(&[(0.0, 0.0), (5.0, 0.0), (5.0, 4.0)])
    );
}

#[test]
fn the_last_click_can_be_taken_back() {
    let mut route = start(&board(), (0.0, 0.0));
    for to in [(5.0, 0.0), (8.0, 3.0)] {
        route.move_to(at(to));
        route.fix();
    }
    assert!(route.take_back());
    let preview = route.move_to(at((5.0, 5.0)));
    assert_eq!(through(&preview.fixed.tracks), places(&[(0.0, 0.0), (5.0, 0.0)]));
    assert_eq!(through(&preview.head.tracks), places(&[(5.0, 0.0), (5.0, 5.0)]));
    assert!(route.take_back());
    assert!(!route.take_back());
    assert!(route.command().is_none());
}

#[test]
fn it_arrives_on_a_pad_a_via_and_the_middle_of_a_track_of_its_net_alone() {
    let mut board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 0.0)), pad(2, (0.0, 10.0))]);
    board.tracks = vec![track(1, 0, (20.0, -5.0), (20.0, 5.0))].into();
    board.vias = vec![via(1, (0, 3), (10.0, 5.0))].into();
    for (to, middle) in [
        ((10.2, 0.1), (10.0, 0.0)),
        ((10.1, 4.9), (10.0, 5.0)),
        ((19.95, 2.0), (20.0, 2.0)),
    ] {
        let mut route = start(&board, (0.0, 0.0));
        route.move_to(at(to));
        assert_eq!(route.fix(), Fixed::Arrived);
        assert!(route.is_done());
        assert_eq!(route.preview().end, at(middle));
        // Nothing follows the pointer any more, until it is taken back.
        assert_eq!(route.move_to(at((3.0, 3.0))).head, Laid::default());
        assert!(route.take_back() && !route.is_done());
    }
    let mut route = start(&board, (0.0, 0.0));
    let preview = route.move_to(at((0.0, 10.0)));
    assert!(!preview.arrives && preview.on.is_none());
    // The middle of the track stays half the pad, the clearance and half the track away.
    assert_eq!(preview.end, at((0.0, 9.2)));
}

#[test]
fn a_through_via_leads_to_another_layer() {
    let mut route = start(&board(), (0.0, 0.0));
    route.change_layer(BOTTOM, Through::All);
    let preview = route.move_to(at((5.0, 0.0)));
    let [new] = &preview.head.vias[..] else { panic!() };
    assert_eq!((new.at, new.size, new.drill), (at((5.0, 0.0)), mm(0.6), mm(0.3)));
    assert_eq!((new.kind, new.span), (ViaKind::Through, (TOP, BOTTOM)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), BOTTOM);
    let after = route.move_to(at((9.0, 0.0)));
    assert_eq!(after.head.tracks[0].layer, BOTTOM);
    assert_eq!(after.fixed.vias, std::slice::from_ref(new));
    // Taking it back returns to the first layer.
    route.take_back();
    assert_eq!(route.layer(), TOP);
}

#[test]
fn vias_between_layers_go_no_further_than_asked() {
    let kinds = [
        (TOP, LayerId(1), Through::Between, ViaKind::Blind),
        (LayerId(1), LayerId(2), Through::Between, ViaKind::Buried),
        (LayerId(2), BOTTOM, Through::Micro, ViaKind::Micro),
        (TOP, BOTTOM, Through::Between, ViaKind::Through),
        (BOTTOM, LayerId(2), Through::Between, ViaKind::Blind),
    ];
    for (from, to, through, kind) in kinds {
        let mut route = start_with(&board(), (0.0, 0.0), Options::on(from));
        route.move_to(at((5.0, 0.0)));
        let preview = route.change_layer(to, through);
        let [new] = &preview.head.vias[..] else { panic!() };
        assert_eq!((new.kind, new.span), (kind, (from.min(to), from.max(to))));
        assert_eq!(new.pads, (from.min(to).0..=from.max(to).0).map(LayerId).collect());
    }
}

#[test]
fn vias_keep_to_the_spans_of_the_stack() {
    let span = |from, to, is_micro| ViaSpan {
        layers: (LayerId(from), LayerId(to)),
        is_micro,
    };
    let through = span(0, 3, false);
    let board = Board {
        spans: vec![through, span(0, 1, true), span(0, 2, false)].into(),
        ..board()
    };
    let cases = [
        (0, 1, Through::Between, span(0, 1, true), ViaKind::Micro),
        (0, 1, Through::All, through, ViaKind::Through),
        (0, 2, Through::Micro, span(0, 2, false), ViaKind::Blind),
        // The shortest that joins the two goes on to a layer that is not asked for.
        (1, 2, Through::Between, span(0, 2, false), ViaKind::Blind),
        (3, 2, Through::Between, through, ViaKind::Through),
    ];
    for (from, to, how, wanted, kind) in cases {
        let mut route = start_with(&board, (0.0, 0.0), Options::on(LayerId(from)));
        route.move_to(at((5.0, 0.0)));
        let preview = route.change_layer(LayerId(to), how);
        let [new] = &preview.head.vias[..] else { panic!() };
        assert_eq!((new.kind, new.span), (kind, wanted.layers), "{from} to {to}, {how:?}");
        assert!(board.has_span_for(new));
    }
}

#[test]
fn a_via_keeps_from_things_on_layers_the_track_never_sees() {
    let board = with_tracks(vec![track(1, 2, (5.0, -5.0), (5.0, 5.0))]);
    let mut route = start(&board, (0.0, 0.0));
    route.change_layer(BOTTOM, Through::All);
    let preview = route.move_to(at((4.8, 0.0)));
    // Half the via, the clearance and half the other track.
    assert_eq!(preview.head.vias[0].at, at((4.4, 0.0)));
    assert!(!preview.arrives);
}

#[test]
fn no_via_is_needed_where_a_pad_is_on_both_layers() {
    let mut wide = pad(1, (0.0, 0.0));
    (wide.layers, wide.kind, wide.drill) = (on(&[0, 1, 2, 3]), PadKind::Through, Some((mm(0.5), mm(0.5))));
    let far = Pad {
        at: at((8.0, 0.0)),
        ..wide.clone()
    };
    let mut route = start(&with_pads(vec![wide, far]), (0.0, 0.0));
    route.change_layer(BOTTOM, Through::All);
    assert_eq!(route.layer(), BOTTOM);
    route.move_to(at((8.0, 0.0)));
    route.change_layer(TOP, Through::All);
    // It goes on from the far pad on the other side.
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), TOP);
    assert!(route.preview().fixed.vias.is_empty());
}

#[test]
fn the_width_changes_from_the_last_click_on_and_stays_within_the_rules() {
    let mut board = board();
    board.limits = Arc::new(Limits {
        track_width: Some(mm(0.15)),
        ..Limits::default()
    });
    let mut route = start(&board, (0.0, 0.0));
    route.move_to(at((5.0, 0.0)));
    route.fix();
    let preview = route.set_width(Some(mm(0.5)));
    assert_eq!(preview.fixed.tracks[0].width, mm(0.2));
    let preview = route.move_to(at((9.0, 0.0)));
    assert_eq!(preview.head.tracks[0].width, mm(0.5));
    route.set_width(Some(mm(0.05)));
    assert_eq!(route.width(), mm(0.15));
    assert_eq!(route.widths().least, mm(0.15));
    route.set_width(None);
    assert_eq!(route.width(), mm(0.2));
}

#[test]
fn it_is_laid_as_one_step_that_can_be_undone() {
    let board = with_pads(vec![pad(1, (0.0, 0.0)), pad(1, (10.0, 4.0))]);
    let mut route = start(&board, (0.0, 0.0));
    route.change_layer(BOTTOM, Through::All);
    route.move_to(at((3.0, 0.0)));
    route.fix();
    route.move_to(at((6.0, 0.0)));
    route.change_layer(TOP, Through::All);
    route.fix();
    route.move_to(at((10.0, 4.0)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let command = route.command().unwrap();
    let Command::Route { remove, add, .. } = &command else {
        panic!()
    };
    assert!(remove.is_empty());
    assert_eq!(add.iter().filter(|new| matches!(new, New::Via(_))).count(), 2);
    let mut history = ecad_edit::History::new(board.clone());
    history.apply(&command).unwrap();
    let joined = ecad_connect::Connectivity::new(history.board());
    assert_eq!(joined.missing_on(NetId(1)), 0);
    history.undo();
    assert!(history.board().tracks.is_empty() && history.board().vias.is_empty());
}
