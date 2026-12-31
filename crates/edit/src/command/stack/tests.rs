use super::*;
use crate::{Command, History};

/// Four layers of copper with mask on both sides, 1.6 mm thick.
fn board() -> Board {
    let layer = |name: &str| Layer {
        name: name.into(),
        title: None,
        kind: match name.split_once('.') {
            Some((_, "Cu")) => LayerKind::Copper(CopperUse::Signal),
            Some((_, "Mask")) => LayerKind::Mask,
            _ => LayerKind::User,
        },
        side: match name {
            "F.Cu" => Side::Top,
            "B.Cu" => Side::Bottom,
            _ => Side::Inner,
        },
    };
    let names = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu", "F.Mask", "B.Mask"];
    let bare = Board {
        thickness: 1_600_000,
        layers: Arc::new(names.into_iter().map(layer).collect()),
        ..Default::default()
    };
    Command::Stack(StackEdit::Start).on(&bare).unwrap().board
}

fn set(sheet: usize, to: SheetSetting, mirrored: bool) -> Command {
    Command::Stack(StackEdit::Sheet { sheet, to, mirrored })
}

fn thicknesses(board: &Board) -> Vec<Nm> {
    board.stackup.iter().map(|s| s.thickness / 1000).collect()
}

#[test]
fn a_board_without_a_stack_gets_an_even_one() {
    let board = board();
    // (1600 - 4 × 35 - 2 × 10) / 3 = 480
    assert_eq!(thicknesses(&board), [10, 35, 480, 35, 480, 35, 480, 35, 10]);
    assert!(is_symmetric(&board.stackup) && board.thickness == 1_600_000);
    let again = Command::Stack(StackEdit::Start).on(&board);
    assert!(again.is_err(), "it has one now");
    let thin = Board {
        thickness: 100_000,
        stackup: Arc::default(),
        ..board
    };
    assert!(Command::Stack(StackEdit::Start).on(&thin).is_err());
}

#[test]
fn a_change_reaches_the_opposite_sheet_only_when_asked() {
    let board = board();
    let thin = SheetSetting::Thickness(100_000);
    let both = set(2, thin.clone(), true).on(&board).unwrap().board;
    assert_eq!(thicknesses(&both), [10, 35, 100, 35, 480, 35, 100, 35, 10]);
    assert_eq!(both.thickness, 840_000, "the board is as thick as its sheets");
    let one = set(2, thin, false).on(&board).unwrap().board;
    assert!(is_symmetric(&both.stackup) && !is_symmetric(&one.stackup));
    let middle = set(4, SheetSetting::Prepreg(true), true).on(&board).unwrap().board;
    assert_eq!(middle.stackup[4].kind, StackKind::Prepreg);
    let plane = set(3, SheetSetting::Use(CopperUse::Power), true)
        .on(&board)
        .unwrap()
        .board;
    let uses = plane.copper().map(|l| plane.layers[l.0 as usize].kind);
    let [signal, power] = [CopperUse::Signal, CopperUse::Power].map(LayerKind::Copper);
    assert_eq!(uses.collect::<Vec<_>>(), [signal, power, signal, signal]);
}

#[test]
fn what_cannot_be_real_is_refused() {
    let board = board();
    let refused = [
        (2, SheetSetting::Thickness(999)),
        (2, SheetSetting::Thickness(10_000_001)),
        (2, SheetSetting::Permittivity(0.99)),
        (2, SheetSetting::Permittivity(f64::NAN)),
        (2, SheetSetting::LossTangent(-0.01)),
        (2, SheetSetting::Use(CopperUse::Power)),
        (1, SheetSetting::Permittivity(4.0)),
        (1, SheetSetting::Prepreg(true)),
        (0, SheetSetting::Prepreg(true)),
        (9, SheetSetting::Thickness(35_000)),
    ];
    for (sheet, to) in refused {
        assert!(set(sheet, to.clone(), true).on(&board).is_err(), "{sheet} {to:?}");
    }
    for v in [1_000, 10_000_000] {
        assert!(set(2, SheetSetting::Thickness(v), true).on(&board).is_ok());
    }
}

#[test]
fn a_change_is_one_step_and_goes_back_whole() {
    let mut history = History::new(board());
    let before = history.board().clone();
    let same = history.apply(&set(1, SheetSetting::Thickness(35_000), true)).unwrap();
    assert!(same.change.is_empty() && history.depth() == 0, "nothing is different");
    let to = SheetSetting::Material {
        name: "RO4350B".into(),
        permittivity: 3.66,
        loss_tangent: 0.0037,
    };
    let done = history.apply(&set(2, to, true)).unwrap();
    assert!(done.change.restacked && !done.change.is_only_copper());
    assert!(history.is_filled(), "no copper runs elsewhere for it");
    history
        .apply(&set(3, SheetSetting::Use(CopperUse::Power), true))
        .unwrap();
    history.apply(&set(3, SheetSetting::Thickness(70_000), true)).unwrap();
    assert_eq!(history.labels().next(), Some("Change layer stack"));
    let after = history.board().clone();
    let parts = |b: &Board| (b.thickness, b.layers.clone(), b.stackup.clone());
    assert_eq!(history.go_to(0).len(), 3);
    assert_eq!(parts(history.board()), parts(&before));
    history.go_to(3);
    assert_eq!(parts(history.board()), parts(&after));
}

fn kinds(plan: &Relayered) -> String {
    let letter = |(sheet, _): &(StackLayer, _)| match sheet.kind {
        StackKind::Copper(_) => 'C',
        StackKind::Core => 'o',
        StackKind::Prepreg => 'p',
        StackKind::Finish => '-',
    };
    plan.sheets.iter().map(letter).collect()
}

/// Which layers the new ones were, with a dot for one that is new.
fn were(plan: &Relayered) -> String {
    let one = |(_, was): &(Layer, Option<LayerId>)| was.map_or(".".to_owned(), |l| l.0.to_string());
    plan.copper.iter().map(one).collect()
}

/// The board as it would be with nothing on it.
fn bare(board: &Board, plan: &Relayered) -> Board {
    let others = board.layers.iter().skip(board.copper().count()).cloned();
    Board {
        layers: Arc::new(plan.copper.iter().map(|c| c.0.clone()).chain(others).collect()),
        stackup: Arc::new(plan.sheets.iter().map(|s| s.0.clone()).collect()),
        ..board.clone()
    }
}

#[test]
fn copper_layers_are_added_in_pairs_as_far_from_either_side() {
    let mut board = board();
    Arc::make_mut(&mut board.layers)[1].title = Some("GND".into());
    // -CoCpCoC-
    let below = |n| add_layers(&board, LayerId(n), true).unwrap();
    let top = below(0);
    assert_eq!((kinds(&top).as_str(), were(&top).as_str()), ("-CpCoCpCoCpC-", "0.12.3"));
    let middle = below(1);
    assert_eq!(
        (kinds(&middle).as_str(), were(&middle).as_str()),
        ("-CoCpCpCpCoC-", "01..23")
    );
    let names: Vec<&str> = top.copper.iter().map(|c| &*c.0.name).collect();
    assert_eq!(names, ["F.Cu", "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "B.Cu"]);
    assert_eq!(
        top.copper[2].0.title.as_deref(),
        Some("GND"),
        "a name goes with its layer"
    );
    assert_eq!(top.sheets[4].0.name.as_ref(), "dielectric 2");
    let new = bare(&board, &top);
    assert!(is_symmetric(&new.stackup) && known(&new));
    // The same pair, asked for from the other side.
    assert_eq!(add_layers(&board, LayerId(3), false).unwrap(), top);
    assert!(add_layers(&board, LayerId(0), false).is_err());
    assert!(add_layers(&board, LayerId(3), true).is_err());
    assert!(add_layers(&board, LayerId(9), true).is_err());
}

fn known(board: &Board) -> bool {
    let copper = board.stackup.iter().filter_map(|s| match s.kind {
        StackKind::Copper(layer) => Some((layer, s.name.clone())),
        _ => None,
    });
    copper.eq(board.copper().map(|l| (l, board.layers[l.0 as usize].name.clone())))
}

#[test]
fn a_pair_that_was_added_can_go_again() {
    let board = board();
    for (beside, is_below) in [(0, true), (1, true), (1, false), (2, true), (3, false)] {
        let more = add_layers(&board, LayerId(beside), is_below).unwrap();
        let added = more.copper.iter().position(|c| c.1.is_none()).unwrap();
        let new = bare(&board, &more);
        let back = remove_layers(&new, LayerId(added as u8)).unwrap();
        let back = bare(&new, &back);
        assert_eq!(back.layers, board.layers, "beside {beside}");
        assert!(is_symmetric(&back.stackup) && known(&back));
    }
    assert!(remove_layers(&board, LayerId(0)).is_err() && remove_layers(&board, LayerId(3)).is_err());
}

#[test]
fn there_are_between_2_and_32_copper_layers() {
    let mut board = board();
    while let Ok(plan) = add_layers(&board, LayerId(1), true) {
        board = bare(&board, &plan);
    }
    assert_eq!(board.copper().count(), 32);
    while let Ok(plan) = remove_layers(&board, LayerId(1)) {
        board = bare(&board, &plan);
    }
    assert_eq!((board.copper().count(), kinds_of(&board).as_str()), (2, "-CoC-"));
    let without = Board {
        stackup: Arc::default(),
        ..board
    };
    assert!(add_layers(&without, LayerId(0), true).is_err(), "it has no stack");
}

fn kinds_of(board: &Board) -> String {
    let sheets = board.stackup.iter().cloned().map(|s| (s, None)).collect();
    kinds(&Relayered { copper: vec![], sheets })
}

#[test]
fn a_layer_stays_while_a_via_ends_on_it() {
    let mut board = board();
    board.vias = Arc::new(vec![blind(0, 3)]);
    assert!(remove_layers(&board, LayerId(1)).is_ok());
    board.vias = Arc::new(vec![blind(0, 2)]);
    assert!(
        remove_layers(&board, LayerId(1)).is_err(),
        "it ends on the opposite one"
    );
}

fn span(from: u8, to: u8, is_micro: bool) -> ViaSpan {
    ViaSpan {
        layers: (LayerId(from), LayerId(to)),
        is_micro,
    }
}

fn blind(from: u8, to: u8) -> Via {
    Via {
        span: (LayerId(from), LayerId(to)),
        at: Point::ZERO,
        size: 600_000,
        drill: 300_000,
        kind: ViaKind::Blind,
        pads: LayerSet::default(),
        net: NetId::NONE,
        ..Default::default()
    }
}

#[test]
fn via_spans_start_with_those_in_use_and_keep_plain_vias() {
    let mut board = board();
    board.vias = Arc::new(vec![blind(1, 2), blind(1, 2), blind(0, 3)]);
    assert!(board.has_span_for(&blind(0, 1)), "nobody has said");
    let mut history = History::new(board);
    let mut change = |edit| {
        history
            .apply(&Command::Stack(edit))
            .map(|done| done.board.spans.to_vec())
    };
    let through = span(0, 3, false);
    let limited = change(StackEdit::LimitVias(true)).unwrap();
    assert_eq!(limited, [through, span(1, 2, false)]);
    let more = change(StackEdit::AddSpan(span(1, 0, true))).unwrap();
    assert_eq!(
        more,
        [through, span(0, 1, true), span(1, 2, false)],
        "the upper layer first"
    );
    for refused in [span(0, 1, true), span(2, 2, false), span(0, 9, false)] {
        assert!(change(StackEdit::AddSpan(refused)).is_err());
    }
    assert!(change(StackEdit::RemoveSpan(through)).is_err());
    assert_eq!(change(StackEdit::RemoveSpan(span(1, 2, false))).unwrap().len(), 2);
    let board = history.board();
    assert!(!board.has_span_for(&blind(1, 2)) && board.has_span_for(&blind(0, 3)));
    assert_eq!(board.thickness, 1_600_000, "it is as thick as before");
    assert!(history.undo().unwrap().restacked);
    assert_eq!(*history.board().spans, more);
    history.go_to(0);
    assert!(history.board().spans.is_empty());
    history.redo();
    assert_eq!(*history.board().spans, limited);
}

#[test]
fn via_spans_follow_their_layers() {
    let mut board = board();
    board.spans = Arc::new(vec![span(0, 3, false), span(0, 1, true), span(1, 2, false)]);
    let more = add_layers(&board, LayerId(0), true).unwrap();
    assert_eq!(
        more.spans(&board),
        [span(0, 5, false), span(0, 2, true), span(2, 3, false)]
    );
    assert!(remove_layers(&board, LayerId(1)).is_err(), "a span ends there");
    board.spans = Arc::new(vec![span(0, 3, false)]);
    let fewer = remove_layers(&board, LayerId(1)).unwrap();
    assert_eq!(fewer.spans(&board), [span(0, 1, false)]);
}

#[test]
fn via_rules_are_one_step_and_refuse_what_cannot_be() {
    let mut history = History::new(board());
    let mut rules = ViaRules {
        in_pad: ViaInPad::FilledAndCapped,
        stacked_microvias: Some(2),
        ..ViaRules::default()
    };
    rules.of_mut(ViaKind::Micro).aspect_ratio = Some(0.8);
    rules.of_mut(ViaKind::Micro).cover.filled = Some(true);
    assert!(
        history
            .apply(&Command::Stack(StackEdit::ViaRules(rules.clone())))
            .is_ok()
    );
    assert_eq!(*history.board().via_rules, rules);
    for wrong in [Some(0.0), Some(-1.0), Some(101.0), Some(f64::NAN)] {
        let mut bad = rules.clone();
        bad.of_mut(ViaKind::Through).aspect_ratio = wrong;
        assert!(
            history.apply(&Command::Stack(StackEdit::ViaRules(bad))).is_err(),
            "{wrong:?}"
        );
    }
    let none_stacked = ViaRules {
        stacked_microvias: Some(0),
        ..rules.clone()
    };
    assert!(
        history
            .apply(&Command::Stack(StackEdit::ViaRules(none_stacked)))
            .is_err()
    );
    assert!(history.undo().unwrap().restacked);
    assert_eq!(*history.board().via_rules, ViaRules::default());
    history.redo();
    assert_eq!(*history.board().via_rules, rules);
}

#[test]
fn what_closes_a_via_changes_for_all_selected_at_once() {
    let mut board = board();
    board.vias = Arc::new(vec![blind(0, 1), blind(0, 1)]);
    let mut history = History::new(board);
    let items = vec![crate::Item::Via(0), crate::Item::Via(1)];
    let vii = Cover {
        filled: Some(true),
        capped: Some(true),
        ..Cover::default()
    };
    let to = crate::Setting::Cover(vii);
    history
        .apply(&Command::Set {
            items: items.clone(),
            to,
        })
        .unwrap();
    let part = crate::Setting::CoverPart(crate::CoverPart::Tented(1), Some(false));
    history
        .apply(&Command::Set {
            items: vec![crate::Item::Via(1)],
            to: part,
        })
        .unwrap();
    let covers: Vec<Cover> = history.board().vias.iter().map(|v| v.cover).collect();
    assert_eq!(covers[0], vii);
    assert_eq!(
        covers[1],
        Cover {
            tented: [None, Some(false)],
            ..vii
        }
    );
    history.undo();
    history.undo();
    assert!(history.board().vias.iter().all(|v| v.cover == Cover::default()));
}

#[test]
fn mask_is_coloured_on_one_side_or_both() {
    let mut board = board();
    for layer in Arc::make_mut(&mut board.layers) {
        match &*layer.name {
            "F.Mask" => layer.side = Side::Top,
            "B.Mask" => layer.side = Side::Bottom,
            _ => {}
        }
    }
    let mask = |side, colour: Option<&str>| {
        Command::Stack(StackEdit::Colour {
            kind: LayerKind::Mask,
            side,
            colour: colour.map(Into::into),
        })
    };
    let colours = |board: &Board| {
        let [first, .., last] = &board.stackup[..] else {
            panic!()
        };
        [first, last].map(|sheet| sheet.colour.as_deref().map(str::to_owned))
    };
    let mut history = History::new(board.clone());
    history.apply(&mask(None, Some("Blue"))).unwrap();
    assert_eq!(colours(history.board()), [Some("Blue".into()), Some("Blue".into())]);
    history.apply(&mask(Some(Side::Bottom), None)).unwrap();
    assert_eq!(colours(history.board()), [Some("Blue".into()), None]);
    history.apply(&mask(None, Some("#111111D4"))).unwrap();
    history.apply_more(&mask(None, Some("#222222D4"))).unwrap();
    history.apply_more(&mask(None, Some("#333333D4"))).unwrap();
    history.undo();
    assert_eq!(
        colours(history.board()),
        [Some("Blue".into()), None],
        "a drag is one step"
    );
    history.undo();
    history.undo();
    assert_eq!(history.board().stackup, board.stackup);

    let print = StackEdit::Colour {
        kind: LayerKind::Silk,
        side: None,
        colour: None,
    };
    assert!(Command::Stack(print).on(&board).is_err(), "it has no silkscreen");
    board.stackup = Arc::default();
    assert!(mask(None, Some("Blue")).on(&board).is_err(), "nothing to keep it in");
}
