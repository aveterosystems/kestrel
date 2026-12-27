//! What comes back: the commands that draw it, how good the drawing is, or why there is none.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ecad_edit::schematic::{Command, Outcome};
use ecad_model::{Nm, Schematic, to_mm};

use crate::Pin;

/// A finished drawing. Nothing of it is in the schematic yet.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// What to do, one after another.
    pub commands: Vec<Command>,
    /// What each of them led to, for [`ecad_edit::schematic::History::apply_as_one`].
    pub outcomes: Vec<Outcome>,
    /// The schematic with the drawing on it.
    pub schematic: Schematic,
    /// The references of the new parts, by what the request called them.
    pub references: Vec<(Arc<str>, Arc<str>)>,
    /// Parts that were drawn again although only a pin of theirs was to be cut.
    pub moved: Vec<Arc<str>>,
    /// Names from the request that aren't on the sheet, as a wire joins the whole net and the name told no more than
    /// that. Whatever joins one of these nets later has to go by a pin of it.
    pub unnamed: Vec<Arc<str>>,
    /// Pins of the request that have a no-connect mark now and had none, as the request calls them.
    pub marked: Vec<Pin>,
    pub figures: Figures,
}

/// How easy a sheet is to read, in figures. Fewer is better.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    /// Places where two wires cross without being joined.
    pub crossings: usize,
    pub wire_length: Nm,
    pub bends: usize,
    /// Pairs of symbols, texts and labels that lie on each other, and wires through any of them.
    pub overlaps: usize,
    /// How many wires join pins, in the sense that three pins on one wire are two joins.
    pub joins: usize,
    /// How many joins go by name instead: labels, and symbols of supplies are counted by themselves.
    pub by_label: usize,
    pub by_supply: usize,
}

/// Why nothing was drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// What was asked for can't be done, in a sentence for the user.
    Unfit(String),
    /// The sheet has too little room. `needed` is the width and height of paper that would do.
    NoRoom {
        needed: (Nm, Nm),
    },
    /// The lines or frames on the sheet leave too little room around this part.
    Hemmed(Arc<str>),
    Stopped,
}

/// Says why something can't be done.
pub(crate) fn unfit<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error::Unfit(why.into()))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unfit(why) => f.write_str(why),
            Self::NoRoom { needed: (w, h) } => {
                let (w, h) = (to_mm(*w).ceil(), to_mm(*h).ceil());
                match next_paper(w, h) {
                    Some(paper) => write!(f, "No room on this sheet. It needs {w} × {h} mm: use {paper} paper."),
                    None => write!(f, "No room on this sheet. It needs {w} × {h} mm: use more sheets."),
                }
            }
            Self::Hemmed(part) => write!(
                f,
                "No room between the lines around {part}. Move them further apart first."
            ),
            Self::Stopped => f.write_str("Stopped."),
        }
    }
}

impl std::error::Error for Error {}

impl From<ecad_edit::schematic::Error> for Error {
    fn from(error: ecad_edit::schematic::Error) -> Self {
        Self::Unfit(error.to_string())
    }
}

/// The smallest paper at least this large, in millimetres.
fn next_paper(w: f64, h: f64) -> Option<&'static str> {
    ["A4", "A3", "A2", "A1", "A0"].into_iter().find(|name| {
        let (wide, high) = ecad_nets::paper(name);
        to_mm(wide) >= w && to_mm(high) >= h
    })
}

/// How far it has come, of `of` steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub of: usize,
}

/// For stopping it and following it from another thread.
#[derive(Clone, Copy, Default)]
pub struct Watch<'a> {
    pub stop: Option<&'a AtomicBool>,
    pub progress: Option<&'a (dyn Fn(Progress) + Sync)>,
}

impl Watch<'_> {
    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            return Err(Error::Stopped);
        }
        Ok(())
    }

    pub(crate) fn tell(&self, done: usize, of: usize) {
        if let Some(tell) = self.progress {
            tell(Progress { done, of });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_that_is_too_small_says_which_paper_would_do() {
        let needed = (ecad_model::mm(380.0), ecad_model::mm(250.0));
        assert_eq!(
            Error::NoRoom { needed }.to_string(),
            "No room on this sheet. It needs 380 × 250 mm: use A3 paper."
        );
    }
}
