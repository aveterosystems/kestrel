//! Back drills that do not fit their hole or the board's stack, such as one that would take all the copper of its
//! hole, or one left behind when the hole or the stack changed. KiCad has no such check.

use ecad_model::Board;
use ecad_rules::Item;

use super::{Check, Finding, Kind, item_of, items, never_near, position};

pub(super) const BACK_DRILLS: Check = Check {
    kinds: &[Kind::BackDrill],
    subjects: |scene| items(scene, |scene, item| fault(scene.board, item).is_some()),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        if let Some(note) = fault(scene.board, item) {
            out.push(Finding::new(Kind::BackDrill, [id], position(item)).noting(note));
        }
    },
};

/// What is wrong with the back drills of a via or pad, if anything.
fn fault(board: &Board, item: Item) -> Option<&'static str> {
    let (machining, span, drill) = match item {
        Item::Via(via) => (via.machining.as_deref()?, via.span, via.drill),
        Item::Pad(_, pad) => {
            let through = (board.copper().next()?, board.copper().last()?);
            let drill = pad.drill.map_or(0, |(w, h)| w.min(h));
            (pad.machining.as_deref()?, through, drill)
        }
        _ => return None,
    };
    board.back_drill_fault(machining, span, drill)
}
