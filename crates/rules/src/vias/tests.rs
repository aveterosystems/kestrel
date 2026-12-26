use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::Item;
use crate::sample::*;

fn rules_for(board: &Board) -> Rules {
    Rules::new(board, &DesignSettings::default(), no_text)
}

fn with_rules(rules: ViaRules) -> Board {
    let mut board = board();
    board.via_rules = Arc::new(rules);
    board.footprints = Arc::new(vec![Arc::new(footprint(
        "U1",
        (10.0, 10.0),
        vec![pad("1", GND, (0.0, 0.0))],
    ))]);
    board
}

fn filled_and_capped() -> Cover {
    Cover {
        filled: Some(true),
        capped: Some(true),
        ..Cover::default()
    }
}

#[test]
fn every_type_is_told_apart_and_found_again() {
    for kind in &IPC_4761 {
        assert_eq!(Ipc4761::of(&kind.cover), Some(kind), "{}", kind.name);
    }
    assert_eq!(Ipc4761::name_of(&Cover::default()), "From board setup");
    let half = Cover {
        filled: Some(true),
        ..Cover::default()
    };
    assert_eq!(Ipc4761::name_of(&half), "Custom");
    let usual = Cover {
        tented: [Some(true); 2],
        ..Cover::default()
    };
    assert_eq!(Ipc4761::name_of(&filled_and_capped().or(usual)), "Custom");
    let vii = IPC_4761.last().unwrap();
    assert!(is_filled_and_capped(&vii.cover));
}

#[test]
fn a_via_takes_from_the_setup_what_it_leaves_open() {
    let mut board = board();
    board.cover.filled = Some(true);
    let rules = rules_for(&board);
    let mut via = via(GND, ViaKind::Through, (0.0, 0.0));
    let resolved = rules.cover(&via);
    assert_eq!(resolved.filled, Some(true));
    assert_eq!(resolved.tented, [Some(true); 2], "the setup says nothing of masks");
    assert_eq!(resolved.capped, Some(false));
    via.cover.filled = Some(false);
    assert_eq!(rules.cover(&via).filled, Some(false));
}

#[test]
fn a_via_is_in_a_pad_when_its_hole_reaches_into_the_copper() {
    let board = with_rules(ViaRules::default());
    let rules = rules_for(&board);
    let in_it = via(GND, ViaKind::Through, (10.0, 10.0));
    assert_eq!(rules.pads_of_via(&in_it).len(), 1);
    // The pad reaches 0.5 mm from its middle and the hole 0.15 mm from its own.
    let touching = via(GND, ViaKind::Through, (10.64, 10.0));
    assert_eq!(rules.pads_of_via(&touching).len(), 1);
    let beside = via(GND, ViaKind::Through, (10.66, 10.0));
    assert!(rules.pads_of_via(&beside).is_empty());
    let mut under = via(GND, ViaKind::Buried, (10.0, 10.0));
    under.span = (MIDDLE, BOTTOM);
    assert!(rules.pads_of_via(&under).is_empty(), "it does not come out on the top");
    assert!(rules.pads_of_via(&via(GND, ViaKind::Micro, (10.0, 10.0))).len() == 1);
}

#[test]
fn the_board_says_which_vias_may_be_in_pads() {
    let plain = via(GND, ViaKind::Through, (10.0, 10.0));
    let closed = Via {
        cover: filled_and_capped(),
        ..plain.clone()
    };
    let refused = |rule: ViaInPad, via: &Via| {
        let board = with_rules(ViaRules {
            in_pad: rule,
            ..ViaRules::default()
        });
        let rules = rules_for(&board);
        let found = rules.pads_of_via(via);
        assert_eq!(found.len(), 1);
        let pad = Item::Pad(&board.footprints[0], &board.footprints[0].pads[0]);
        assert_eq!(rules.refuses_in(via, pad), found[0].is_refused());
        assert_eq!(rules.may_be_in_pads(via), !found[0].is_refused());
        found[0].is_refused()
    };
    assert!(!refused(ViaInPad::Allowed, &plain));
    assert!(refused(ViaInPad::FilledAndCapped, &plain));
    assert!(!refused(ViaInPad::FilledAndCapped, &closed));
    assert!(refused(ViaInPad::Refused, &closed));
}

#[test]
fn a_hole_is_as_deep_as_the_board_it_goes_through() {
    let mut rules = ViaRules::default();
    rules.of_mut(ViaKind::Through).aspect_ratio = Some(5.0);
    let mut board = with_rules(rules);
    board.thickness = mm(1.6);
    let rules = rules_for(&board);
    let via = via(GND, ViaKind::Through, (0.0, 0.0));
    let ratio = rules.aspect_ratio(&via).unwrap();
    assert_eq!(ratio.depth, mm(1.6));
    assert!((ratio.found - 1.6 / 0.3).abs() < 1e-9);
    assert!(ratio.is_too_deep());
    let wider = Via {
        drill: mm(0.32),
        ..via.clone()
    };
    assert!(
        !rules.aspect_ratio(&wider).unwrap().is_too_deep(),
        "exactly 5 is allowed"
    );
    let blind = super::super::sample::via(GND, ViaKind::Blind, (0.0, 0.0));
    let ratio = rules.aspect_ratio(&blind).unwrap();
    assert_eq!((ratio.depth, ratio.most), (mm(0.8), None));
    assert!(rules.aspect_ratio(&Via { drill: 0, ..via }).is_none());
}
