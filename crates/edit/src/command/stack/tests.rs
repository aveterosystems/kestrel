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
        side: Side::Inner,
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
