//! The Export window: the files that a board maker and an assembler need.
//!
//! The files themselves are made by `ecad-fab`.
//!
//! - `choices`: what the user chose, which is remembered, and what that asks of `ecad-fab`; `places`: where files of
//!   each design went, and which of them are ours
//! - `unread`: what the files will lack, as it was not read of the board, in plain words
//! - `warnings`: what to know before files are made, and the way to each
//! - `drawings`: PDFs of the schematic and the board, which printing uses as well
//! - `run`: making and writing them in the background, stopping that, and asking before files of others are replaced
//! - `print`: printing the drawing in use through the system
//! - `view`: the window; `more`: the choices that are folded away; `outcome`: what was written

mod choices;
mod drawings;
mod more;
mod outcome;
mod places;
mod print;
mod run;
#[cfg(test)]
mod tests;
mod unread;
mod view;
mod warnings;

use std::sync::Arc;

use ecad_fab::{Progress, Report, Target};
use ecad_model::LayerSet;
use gpui::Task;

use crate::design::Design;

pub(crate) use choices::Choices;

/// The files of the design that is open, and what is being done for them.
pub(crate) struct Export {
    stage: Stage,
    /// What became of the last try when there are no files to show for it.
    note: Option<String>,
    /// Layers that a maker needs and that are left out all the same. It holds for this board alone, so that no other
    /// goes out without its copper.
    without: LayerSet,
    /// What the files will lack, as it was not read of the board.
    unread: Vec<String>,
    lists_unread: bool,
    lists_findings: bool,
    /// A PDF on its way to the printer.
    printing: Option<Task<()>>,
}

#[derive(Default)]
enum Stage {
    #[default]
    Choosing,
    Working(Working),
    Done(Outcome),
}

/// Files on their way. They stop when this goes.
struct Working {
    progress: Arc<Progress>,
    /// How far they are, in per cent, as it was last shown.
    percent: u32,
    _tasks: [Task<()>; 2],
}

impl Drop for Working {
    fn drop(&mut self) {
        self.progress.stop();
    }
}

/// What was written, and where.
struct Outcome {
    design: String,
    target: Target,
    report: Report,
    /// The user has seen it, so the window starts over when it opens again.
    is_seen: bool,
}

impl Export {
    pub(crate) fn new(design: &Design) -> Self {
        Self {
            stage: Stage::default(),
            note: None,
            without: LayerSet::default(),
            unread: unread::of(design),
            lists_unread: false,
            lists_findings: false,
            printing: None,
        }
    }

    /// Starts over with another design. Files on their way are made to their end, as the user asked for them.
    pub(crate) fn open(&mut self, design: &Design) {
        let stage = match std::mem::take(&mut self.stage) {
            working @ Stage::Working(_) => working,
            _ => Stage::Choosing,
        };
        let printing = self.printing.take();
        *self = Self {
            stage,
            printing,
            ..Self::new(design)
        };
    }
}
