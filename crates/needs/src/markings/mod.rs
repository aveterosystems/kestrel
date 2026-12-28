//! What the silkscreen of a board has to say, besides the references: what connectors, buttons and lights are for, what
//! is on each pin, which way round things go, and what the board is called.
//!
//! The rules and where they are from are in `docs/SILKSCREEN.md`.
//!
//! - `functions`: what a connector, a button, a light, a jumper or a test point is for
//! - `words`: what of a value says that, and what is only a part number
//! - `pins`: what is on each pin of a header or a terminal block
//! - `ratings`: voltages and currents at connectors, and warnings of dangerous ones
//! - `marks`: pin 1 and polarity, where the footprint doesn't show them
//! - `title`: the name of the board, its revision and its date
//! - `telling`: leaving out what is written already, and what several lights would share
//! - `identity`: telling a marking that is on the board from others, and one that somebody corrected

mod functions;
mod identity;
mod marks;
mod pins;
mod ratings;
mod telling;
#[cfg(test)]
mod tests;
mod title;
mod words;

use std::sync::Arc;

use ecad_model::{Board, Schematic};
use ecad_sim::Loads;

use crate::Circuit;

pub use identity::Identity;

/// What a marking is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MarkingKind {
    /// Of a dangerous voltage.
    Warning,
    /// Pin 1, or which way round a part goes.
    Mark,
    /// What is on a pin.
    Pin,
    /// What a part is for.
    Function,
    /// The name of the board.
    Title,
}

/// What a marking is about.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MarkingAbout {
    Board,
    /// By its place in the board's list of parts.
    Part(usize),
    /// A part and the number of a pad.
    Pin(usize, Arc<str>),
}

/// A text for the silkscreen.
#[derive(Clone, Debug, PartialEq)]
pub struct Marking {
    pub kind: MarkingKind,
    pub about: MarkingAbout,
    /// With variables such as `${TITLE}` as written. A new line starts a line.
    pub words: String,
}

impl Marking {
    /// What people call the thing it is about: `J2`, `J2.1`, `U3 mark`, `J2 warning` or `board`.
    pub fn name(&self, board: &Board) -> String {
        let reference = |part: usize| board.footprints[part].reference();
        match (&self.about, self.kind) {
            (MarkingAbout::Board, _) => "board".into(),
            (MarkingAbout::Part(part), MarkingKind::Warning) => format!("{} warning", reference(*part)),
            (MarkingAbout::Part(part) | MarkingAbout::Pin(part, _), MarkingKind::Mark) => {
                format!("{} mark", reference(*part))
            }
            (MarkingAbout::Part(part), _) => reference(*part).into(),
            (MarkingAbout::Pin(part, pin), _) => format!("{}.{pin}", reference(*part)),
        }
    }

    /// The part it is about.
    pub fn part(&self) -> Option<usize> {
        match self.about {
            MarkingAbout::Board => None,
            MarkingAbout::Part(part) | MarkingAbout::Pin(part, _) => Some(part),
        }
    }
}

/// The markings a board needs, and the parts nothing in the design says the purpose of, by their places on the board.
pub struct Markings {
    pub all: Vec<Marking>,
    pub unknown: Vec<usize>,
}

/// Works out what the silkscreen has to say, from the design alone.
pub fn markings(board: &Board, schematic: &Schematic, loads: &Loads) -> Markings {
    let circuit = Circuit::read(board, schematic);
    let mut all = Vec::new();
    let mut unknown = Vec::new();
    for part in 0..board.footprints.len() {
        let about = MarkingAbout::Part(part);
        let rating = circuit.rating(part, loads);
        match circuit.function(part) {
            Some(words) => {
                let words = [Some(words.clone()), ratings::beside(rating, &words)];
                let words = words.into_iter().flatten().collect::<Vec<_>>().join("\n");
                all.push(Marking {
                    kind: MarkingKind::Function,
                    about: about.clone(),
                    words,
                });
            }
            None if circuit.wants_function(part) => {
                unknown.push(part);
                all.extend(rating.map(|rating| Marking {
                    kind: MarkingKind::Function,
                    about: about.clone(),
                    words: rating.in_words(),
                }));
            }
            None => {}
        }
        let pins = circuit.pin_markings(part);
        if pins.is_empty() {
            all.extend(circuit.mark(part));
        }
        all.extend(pins);
        all.extend(circuit.danger(part, loads).map(|words| Marking {
            kind: MarkingKind::Warning,
            about,
            words,
        }));
    }
    all.extend(title::title(board, schematic));
    let mut found = Markings { all, unknown };
    found.keep_telling(&circuit);
    found
}
