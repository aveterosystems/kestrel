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

use ecad_model::{Board, Nm, Placement, Point, Rect};
use ecad_rules::shape::pad_centre;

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

    /// Where the parts are once they are turned as it says.
    pub fn turned(&self, board: &Board) -> Vec<(usize, Placement)> {
        let place = |part: usize, middle: Point, quarters: u8| {
            let (own, turn) = (board.footprints[part].place, f64::from(quarters) * 90.0);
            let at = middle + (own.at - middle).rotated(turn);
            let angle = (own.angle + turn).rem_euclid(360.0);
            (part, Placement { at, angle })
        };
        match &self.what {
            Fault::Turned { with, .. } => {
                let pads = |part: usize| {
                    board.footprints[part]
                        .pads
                        .iter()
                        .map(move |pad| pad_centre(pad, &board.footprints[part].place))
                };
                with.iter().map(|&part| place(part, middle(pads(part)), 2)).collect()
            }
            Fault::Facing { with, quarters, .. } => with.iter().map(|&part| place(part, self.at, *quarters)).collect(),
            Fault::OutOfLine { .. } => Vec::new(),
        }
    }
}

/// The middle of the box round some places.
fn middle(all: impl Iterator<Item = Point>) -> Point {
    let around = Rect::around(all);
    Point::new(
        i64::midpoint(around.min.x, around.max.x),
        i64::midpoint(around.min.y, around.max.y),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// Half a turn makes the connections of this part, by its place in the board, so much shorter. Equal parts beside it
    /// turn `with` it, each on its place.
    Turned { part: usize, with: Vec<usize>, saves: Nm },
    /// Turned by so many quarters anticlockwise, `with` the small parts at its pins, this part would have connections so
    /// much shorter.
    Facing {
        part: usize,
        with: Vec<usize>,
        quarters: u8,
        saves: Nm,
    },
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
