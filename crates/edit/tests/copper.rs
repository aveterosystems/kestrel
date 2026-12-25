//! That the copper of areas comes and goes with the steps of the board.

mod common;

use std::sync::Arc;

use common::compare::assert_same;
use common::dice::Dice;
use common::*;
use ecad_edit::*;
use ecad_model::*;

/// Fills the areas in a way that tells every state of the board apart, as a real fill would do near a change. With
/// `most` only the first so many areas get other copper.
fn filled(board: &Board, most: usize) -> Board {
    let mut filled = board.clone();
    let tracks = board.tracks.iter().map(|t| t.width).sum::<Nm>();
    let parts = board.footprints.iter().map(|f| f.place.at.x + f.place.at.y).sum::<Nm>();
    let fill = |zone: &mut Arc<Zone>| {
        let mark = Point::new(tracks + board.tracks.len() as Nm, parts);
        let fills = vec![ZoneFill {
            layer: LayerId(0),
            outline: vec![mark],
            island: false,
        }];
        if zone.fills != fills {
            Arc::make_mut(zone).fills = fills;
        }
    };
    Arc::make_mut(&mut filled.zones).iter_mut().take(most).for_each(fill);
    filled
}

fn fills(board: &Board) -> Vec<Vec<ZoneFill>> {
    board.zones.iter().map(|z| z.fills.clone()).collect()
}

fn shift(x: f64) -> Command {
    Command::Move {
        items: vec![R1],
        by: Point::mm(x, 0.0),
    }
}

#[test]
fn new_copper_is_no_step_and_goes_back_with_the_last_one() {
    let mut h = history();
    assert!(h.is_filled());
    let opened = h.board().clone();
    h.apply(&shift(1.0)).unwrap();
    assert!(!h.is_filled());
    assert_eq!(fills(h.filled_for()), fills(&opened));
    let moved = h.version();
    let change = h.follow(filled(h.board(), 9));
    assert!(change.is_only_copper() && change.refilled == [Item::Zone(0)]);
    assert!(h.is_filled() && h.version() != moved);
    let landed = h.board().clone();
    let back = h.undo().unwrap();
    assert_eq!((back.changed, back.refilled), (vec![R1], vec![Item::Zone(0)]));
    assert_same(h.board(), &opened);
    assert!(h.is_filled() && h.version() == 0 && h.to_undo().is_none());
    assert_eq!(h.redo().unwrap().refilled, [Item::Zone(0)]);
    assert_same(h.board(), &landed);
}

#[test]
fn a_step_that_moves_nothing_leaves_the_copper_as_it_was_filled() {
    let mut h = history();
    let group = Command::Group {
        items: vec![R1, Item::Zone(0)],
    };
    h.apply(&group).unwrap();
    assert!(h.is_filled() && h.depth() == 1);
    h.undo();
    h.apply(&shift(1.0)).unwrap();
    // Old copper stays old, and comes back with the step it was filled for.
    h.apply(&group).unwrap();
    assert!(!h.is_filled());
    h.follow(filled(h.board(), 9));
    let whole = h.board().clone();
    h.undo();
    assert!(!h.is_filled());
    h.redo();
    assert!(h.is_filled());
    assert_same(h.board(), &whole);
}

#[test]
fn a_refill_that_was_asked_for_is_a_step() {
    let mut h = history();
    let opened = h.board().clone();
    let change = h.refill(filled(&opened, 9), true);
    assert_eq!(
        (change.changed, h.to_undo()),
        (vec![Item::Zone(0)], Some("Refill areas"))
    );
    assert!(h.is_filled());
    // The same once more is nothing.
    assert!(h.refill(filled(h.board(), 9), true).is_empty());
    h.undo();
    assert_same(h.board(), &opened);
    // Of areas that are out of date some may stay so.
    h.apply(&shift(1.0)).unwrap();
    h.refill(filled(h.board(), 1), false);
    assert!(!h.is_filled());
}

/// Whatever is done and undone, every state that was filled once has its own copper again.
#[test]
fn every_state_keeps_the_copper_that_was_made_for_it() {
    let mut dice = Dice(7);
    for _ in 0..40 {
        let mut h = history();
        // The board of each state, and whether it was filled.
        let mut states = vec![(h.board().clone(), true)];
        let mut at = 0;
        for _ in 0..60 {
            match dice.below(6) {
                0 | 1 => {
                    let command = dice.command(h.board());
                    let done = h.apply(&command).map(|done| done.change).unwrap_or_default();
                    if !done.is_empty() {
                        let moved = !(done.changed.is_empty() && done.removed.is_empty() && done.added.is_empty());
                        states.truncate(at + 1);
                        states.push((h.board().clone(), !moved && states[at].1));
                        at += 1;
                    }
                }
                2 | 3 => {
                    let whole = filled(h.board(), usize::MAX);
                    h.follow(whole.clone());
                    states[at] = (whole, true);
                }
                4 if h.undo().is_some() => at -= 1,
                5 if h.redo().is_some() => at += 1,
                _ => {}
            }
            let (board, was_filled) = &states[at];
            assert_eq!(h.is_filled(), *was_filled);
            if *was_filled {
                assert_same(h.board(), board);
                assert_same(h.filled_for(), board);
            }
        }
    }
}

#[test]
fn quick_moves_stay_one_step_when_areas_are_filled_between_them() {
    let mut h = history();
    let opened = h.board().clone();
    for _ in 0..3 {
        h.apply_more(&shift(1.0)).unwrap();
        h.follow(filled(h.board(), 9));
    }
    h.apply_more(&shift(1.0)).unwrap();
    assert!(!h.is_filled());
    let landed = filled(h.board(), 9);
    h.follow(landed.clone());
    assert_eq!((h.depth(), h.labels().collect::<Vec<_>>()), (1, vec!["Move R1"]));
    assert_eq!(h.go_to(0).len(), 1);
    assert_same(h.board(), &opened);
    assert_eq!(h.go_to(1).len(), 1);
    assert_same(h.board(), &landed);
    assert!(h.is_filled());
}

#[test]
fn copper_that_nobody_knows_the_age_of_stays_until_there_is_other() {
    let mut h = history();
    let restored = h.board().clone();
    h.forget_copper();
    assert_same(h.board(), &restored);
    assert!(!h.is_filled() && fills(h.filled_for()).concat().is_empty());
    h.follow(restored.clone());
    assert!(h.is_filled());
    assert_same(h.board(), &restored);
    h.refill(filled(&restored, 9), true);
    assert_eq!(h.labels().collect::<Vec<_>>(), ["Refill areas"]);
}

#[test]
fn nets_that_came_during_a_fill_stay() {
    for is_step in [false, true] {
        let mut h = history();
        let during = h.board().clone();
        h.add_nets(vec![("new".into(), NetClass::default())]);
        if is_step {
            h.refill(filled(&during, 9), false);
        } else {
            h.follow(filled(&during, 9));
        }
        assert_eq!(&*h.board().nets.last().unwrap().name, "new");
    }
}
