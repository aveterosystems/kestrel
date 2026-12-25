//! Tracks, rings, holes and vias just too small, and just large enough.

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind};
use ecad_model::*;
use ecad_rules::{Constraint, Item, ItemId};

use super::{Fault, some_track};
use crate::dice::Dice;

/// How much is missing, in nanometres. With none missing all is well.
fn missing(dice: &mut Dice) -> Nm {
    [0, 1, 10, 1_000, 20_000][dice.below(5)]
}

pub fn narrow_track(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let (n, track) = some_track(board, dice)?;
    let rules = checked.rules();
    let asked = rules.ask(Constraint::TrackWidth, Item::Track(&track), None, Some(track.layer));
    let (least, missing) = (asked.min?, missing(dice));
    let mut board = board.clone();
    Arc::make_mut(&mut board.tracks)[n].width = least - missing;
    (least > missing).then(|| Fault {
        board,
        kinds: vec![Kind::TrackWidth],
        items: vec![ItemId::Track(n as u32)],
        is_wrong: missing > 0,
        words: format!("track {n} is {missing} nm too narrow"),
    })
}

/// A via with one length less than is asked by some nanometres.
fn change_via(
    (checked, board, dice): (&Checked, &Board, &mut Dice),
    (constraint, kind): (Constraint, Kind),
    set: fn(&mut Via, Nm),
) -> Option<Fault> {
    let n = dice.below(board.vias.len());
    let via = board.vias.get(n)?;
    let asked = checked.rules().ask(constraint, Item::Via(via), None, Some(via.span.0));
    let (least, missing) = (asked.min?, missing(dice));
    let mut board = board.clone();
    set(&mut Arc::make_mut(&mut board.vias)[n], least - missing);
    let is_micro_hole = via.kind == ViaKind::Micro && kind == Kind::HoleSize;
    (least > missing).then(|| Fault {
        board,
        kinds: vec![if is_micro_hole { Kind::MicroViaHoleSize } else { kind }],
        items: vec![ItemId::Via(n as u32)],
        is_wrong: missing > 0,
        words: format!("{constraint:?} of via {n} is {missing} nm less than {least}"),
    })
}

pub fn small_via(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let what = (Constraint::ViaDiameter, Kind::ViaDiameter);
    change_via((checked, board, dice), what, |via, size| via.size = size)
}

pub fn small_hole(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let what = (Constraint::HoleSize, Kind::HoleSize);
    change_via((checked, board, dice), what, |via, size| via.drill = size)
}

pub fn thin_ring(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let what = (Constraint::AnnularWidth, Kind::AnnularWidth);
    change_via((checked, board, dice), what, |via, ring| {
        via.size = via.drill + 2 * ring
    })
}
