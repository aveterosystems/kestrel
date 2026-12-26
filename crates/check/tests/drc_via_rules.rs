//! Vias in pads, microvias on each other, and holes too deep for their width. KiCad has no such checks to compare
//! with, so the answers are worked out by hand.

mod sketch;

use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_model::{Board, ViaInPad, ViaKind, ViaRules};
use ecad_rules::ItemId;
use sketch::*;

fn part(at: (f64, f64)) -> String {
    let (x, y) = at;
    format!(
        "(footprint \"R\" (layer \"F.Cu\") (at {x} {y}) (property \"Reference\" \"R1\") {})",
        pad(1)
    )
}

fn micro(at: (f64, f64), layers: (&str, &str), drill: f64) -> String {
    let ((x, y), (from, to)) = (at, layers);
    format!("(via micro (at {x} {y}) (size 0.3) (drill {drill}) (layers \"{from}\" \"{to}\") (net 1))\n")
}

fn of_kind(checked: &Checked, kind: Kind) -> Vec<Finding> {
    checked.findings().into_iter().filter(|f| f.kind == kind).collect()
}

fn with(mut board: Board, change: impl FnOnce(&mut ViaRules)) -> Board {
    change(Arc::make_mut(&mut board.via_rules));
    board
}

#[test]
fn a_via_in_a_pad_is_found_once_the_board_asks_for_it() {
    let plain = via(1, (10.0, 10.0), 0.6, 0.3);
    let closed =
        "(via (at 30 10) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (capping yes) (filling yes) (net 1))";
    let beside = via(1, (51.0, 10.0), 0.6, 0.3);
    let body = [
        part((10.0, 10.0)),
        part((30.0, 10.0)),
        part((50.0, 10.0)),
        plain,
        closed.into(),
        beside,
    ]
    .concat();
    let (board, settings) = Files::new("in pad", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    assert!(of_kind(&checked, Kind::ViaInPad).is_empty(), "KiCad allows it");
    let board = with(board, |rules| rules.in_pad = ViaInPad::FilledAndCapped);
    assert!(checked.update(&board, &Progress::default()));
    let found = of_kind(&checked, Kind::ViaInPad);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, [ItemId::Via(0), ItemId::Pad(0, 0)]);
    assert!(
        found[0].note.as_deref().unwrap().contains("pad 1 of R1"),
        "{:?}",
        found[0].note
    );
    let board = with(board, |rules| rules.in_pad = ViaInPad::Refused);
    assert!(checked.update(&board, &Progress::default()));
    let vias: Vec<ItemId> = of_kind(&checked, Kind::ViaInPad).iter().map(|f| f.items[0]).collect();
    assert_eq!(
        vias,
        [ItemId::Via(0), ItemId::Via(1)],
        "the one beside its pad is not in it"
    );
}

#[test]
fn microvias_on_each_other_are_counted_and_staggered_ones_are_not() {
    let stacked = [
        micro((10.0, 10.0), ("F.Cu", "In1.Cu"), 0.1),
        micro((10.0, 10.0), ("In1.Cu", "In2.Cu"), 0.1),
        micro((10.02, 10.0), ("In2.Cu", "B.Cu"), 0.1),
    ];
    let staggered = [
        micro((30.0, 10.0), ("F.Cu", "In1.Cu"), 0.1),
        micro((30.3, 10.0), ("In1.Cu", "In2.Cu"), 0.1),
    ];
    let body = [stacked.concat(), staggered.concat()].concat();
    let (board, settings) = Files::new("stacks", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    assert!(of_kind(&checked, Kind::StackedMicrovias).is_empty());
    let board = with(board, |rules| rules.stacked_microvias = Some(2));
    assert!(checked.update(&board, &Progress::default()));
    let found = of_kind(&checked, Kind::StackedMicrovias);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items, [ItemId::Via(0), ItemId::Via(1), ItemId::Via(2)]);
    assert_eq!(found[0].found, Some(3));
    let board = with(board, |rules| rules.stacked_microvias = Some(1));
    assert!(checked.update(&board, &Progress::default()));
    assert_eq!(
        of_kind(&checked, Kind::StackedMicrovias).len(),
        1,
        "the staggered pair stands on nothing"
    );
    let board = with(board, |rules| rules.stacked_microvias = Some(3));
    assert!(checked.update(&board, &Progress::default()));
    assert!(of_kind(&checked, Kind::StackedMicrovias).is_empty());
}

#[test]
fn a_hole_too_deep_for_its_width_is_found_for_its_kind() {
    // The board is 1.6 mm thick and has no stack, so its four layers are 0.533 mm apart.
    let body = [
        via(1, (10.0, 10.0), 0.4, 0.15),
        via(1, (20.0, 10.0), 0.6, 0.3),
        micro((30.0, 10.0), ("F.Cu", "In1.Cu"), 0.1),
    ]
    .concat();
    let (board, settings) = Files::new("aspect", &body, "", "", "[]").load();
    let mut checked = full(&board, &settings);
    assert!(of_kind(&checked, Kind::AspectRatio).is_empty());
    let board = with(board, |rules| {
        rules.of_mut(ViaKind::Through).aspect_ratio = Some(10.0);
        rules.of_mut(ViaKind::Micro).aspect_ratio = Some(1.0);
    });
    assert!(checked.update(&board, &Progress::default()));
    let found = of_kind(&checked, Kind::AspectRatio);
    let items: Vec<(ItemId, Option<i64>)> = found.iter().map(|f| (f.items[0], f.found)).collect();
    // 1.6 / 0.15 is 10.67, and 0.533 / 0.1 is 5.33. The second through via is 5.33 and allowed.
    assert_eq!(items, [(ItemId::Via(0), Some(1067)), (ItemId::Via(2), Some(533))]);
    assert_eq!(found[0].wanted, Some(ecad_check::drc::Limit::AtMost(1000)));
}
