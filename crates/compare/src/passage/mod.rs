//! The way from one state of a design to another, a moment at a time, for a drawing that shows it being made: parts
//! glide to their places, and tracks and wires grow from one end to the other. Where it ends is the later state itself.
//!
//! What is the same in both by its looks doesn't move, as whoever works something out twice gives it other uuids.
//!
//! - [`board`], [`sheet`]: what is there of either at a moment
//! - `growing`: when each piece of copper or wire is reached, from where its net begins

pub mod board;
mod growing;
pub mod sheet;
#[cfg(test)]
mod tests;

pub use board::BoardPassage;
use ecad_model::{Nm, Placement, Point};
pub use sheet::SheetPassage;

/// How long a part takes to its place, in seconds.
const TRAVEL: f64 = 0.55;
/// The least and the most time that all parts take together, and all nets. Whoever works on should not have to wait.
const PARTS: (f64, f64) = (0.3, 2.2);
const NETS: (f64, f64) = (0.7, 3.2);
/// So much later comes one thing after the other, if there are few.
const BEAT: f64 = 0.09;

/// When something begins, and how long it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    from: f64,
    takes: f64,
}

impl Span {
    /// From 0 to 1.
    fn done(self, at: f64) -> f64 {
        match self.takes > 0. {
            true => ((at - self.from) / self.takes).clamp(0., 1.),
            false => f64::from(at >= self.from),
        }
    }

    fn end(self) -> f64 {
        self.from + self.takes
    }
}

/// When the first of `count` things begins after the one before, so that all have begun in time.
fn beat(count: usize, (least, most): (f64, f64)) -> f64 {
    (count as f64 * BEAT).clamp(least, most) / count.max(1) as f64
}

/// Sets out fast and arrives softly.
fn eased(done: f64) -> f64 {
    1. - (1. - done).powi(3)
}

fn between(from: Nm, to: Nm, done: f64) -> Nm {
    from + ((to - from) as f64 * done).round() as Nm
}

fn part_way(from: Point, to: Point, done: f64) -> Point {
    Point::new(between(from.x, to.x, done), between(from.y, to.y, done))
}

/// Turns the shorter way round.
fn glide(from: Placement, to: Placement, done: f64) -> Placement {
    let turn = (to.angle - from.angle + 180.).rem_euclid(360.) - 180.;
    Placement {
        at: part_way(from.at, to.at, done),
        angle: if done >= 1. { to.angle } else { from.angle + turn * done },
        ..to
    }
}
