//! What a strict eye finds in a layout that no design rule forbids, and that makes it look unfinished.
//!
//! - `turned`: small parts that half a turn on the spot would serve better
//! - `facing`: chips, relays and the like whose sides don't face what they go to
//! - `line`: parts of one kind beside each other that just miss one line
//! - `words`: the same in words; `trees`: how long the tracks of a net are at least
//!
//! The limits are where finished boards by P. Salmony (Phil's Lab) stop having any. Tracks that turn back on their way,
//! and those that lie in an area of their own net, aren't told of, as his boards have both.

mod facing;
mod line;
#[cfg(test)]
mod tests;
mod trees;
mod turned;
mod words;

use ecad_model::{Board, Nm, Point};

pub use words::turn;

/// One thing to mend, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Unfinished {
    pub what: Fault,
    pub at: Point,
}

impl Unfinished {
    /// The parts it is about, by their places in the board.
    pub fn parts(&self) -> &[usize] {
        match &self.what {
            Fault::Turned { part, .. } | Fault::Facing { part, .. } => std::slice::from_ref(part),
            Fault::OutOfLine { parts, .. } => parts,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// Half a turn makes the connections of this part, by its place in the board, so much shorter.
    Turned { part: usize, saves: Nm },
    /// Turned by so many quarters anticlockwise, with the small parts at its pins, this part would have connections so
    /// much shorter.
    Facing { part: usize, quarters: u8, saves: Nm },
    /// Two parts of one kind in a row or column, so far out of line.
    OutOfLine { parts: [usize; 2], by: Nm },
}

/// Everything to mend on a board, kind by kind, the worst first. Parts that aren't placed yet, by their places in the
/// board, don't count.
pub fn unfinished(board: &Board, is_placed: impl Fn(usize) -> bool) -> Vec<Unfinished> {
    let mut all = facing::find(board, &is_placed);
    all.extend(turned::find(board, &is_placed));
    all.extend(line::find(board, &is_placed));
    all
}
