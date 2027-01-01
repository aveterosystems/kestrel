//! What is unfinished in words.

use ecad_model::{Board, Nm, to_mm};

use super::{Fault, Unfinished};

impl Unfinished {
    /// Such as “C5 is the wrong way round: half a turn saves 1.79 mm.”
    pub fn line(&self, board: &Board) -> String {
        let part = |n: usize| board.footprints[n].reference();
        match &self.what {
            Fault::Turned { part: n, saves } => {
                format!("{} is the wrong way round: half a turn saves {}.", part(*n), mm(*saves))
            }
            Fault::Facing {
                part: n,
                quarters,
                saves,
            } => format!(
                "{} doesn't face what it goes to: turned by {}° with the small parts at its pins, its connections get \
                 about {} shorter.",
                part(*n),
                u16::from(*quarters) * 90,
                mm(*saves)
            ),
            Fault::OutOfLine { parts: [a, b], by } => {
                format!("{} and {} are {} out of line.", part(*a), part(*b), mm(*by))
            }
        }
    }
}

fn mm(length: Nm) -> String {
    format!("{} mm", (to_mm(length) * 100.0).round() / 100.0)
}
