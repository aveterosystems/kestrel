//! What makes the layout look unfinished, of the parts that are on the board already.

use ecad_check::finish::{self, Unfinished};
use ecad_model::Board;

use crate::kinds::outline;

/// What to mend, the worst of each kind first. On a board without an outline every part counts.
pub fn unfinished(board: &Board) -> Vec<Unfinished> {
    let on_board = outline::parts_on(board);
    finish::unfinished(board, |part| on_board.as_ref().is_none_or(|on| on.contains(&part)))
}
