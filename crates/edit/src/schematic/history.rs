//! The schematic, and the way back and forward through its steps.

use std::sync::Arc;

use ecad_model::*;

use super::change::Change;
use super::command::{Command, Error, Outcome};
use super::work::Work;

/// A schematic with its undo and redo steps.
// shortcut: a step holds every list it changed as a whole, up to about a megabyte for a symbol on the fullest
// sheets, so hold only the changed items as the board does once people run out of memory.
#[derive(Clone, Debug, Default)]
pub struct History {
    schematic: Schematic,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// How many steps there have ever been.
    steps: u64,
}

/// The schematic on the other side of a step.
#[derive(Clone, Debug)]
struct Step {
    name: &'static str,
    number: u64,
    schematic: Schematic,
}

impl History {
    /// Starts from a schematic. What is on it and from no file gets a number of its own.
    pub fn new(mut schematic: Schematic) -> Self {
        let sheets = schematic.sheets.iter().map(Work::numbered);
        let sheets: Vec<Arc<Sheet>> = sheets.collect();
        schematic.sheets = Arc::new(sheets);
        Self {
            schematic,
            ..Self::default()
        }
    }

    /// The schematic as it is now. A clone of it is a snapshot that costs nothing.
    pub fn schematic(&self) -> &Schematic {
        &self.schematic
    }

    /// Carries out a command as one step. When it changes nothing there is no step, and when it fails the
    /// schematic stays as it was.
    pub fn apply(&mut self, command: &Command) -> Result<Outcome, Error> {
        let outcome = command.on(&self.schematic)?;
        self.keep(outcome.schematic.clone(), &outcome.change, command.name());
        Ok(outcome)
    }

    /// Keeps what several commands led to as one step, such as a drag that also turned things, or placing a
    /// part and numbering it. Each of `outcomes` is worked out from the schematic of the one before, and the
    /// first from this one.
    pub fn apply_as_one(&mut self, outcomes: &[Outcome], name: &'static str) -> Change {
        let Some(last) = outcomes.last() else {
            return Change::default();
        };
        let change = Change::between(&self.schematic, &last.schematic);
        self.keep(last.schematic.clone(), &change, name);
        change
    }

    /// The same as part of the last step, as for one more press of an arrow key.
    pub fn apply_more(&mut self, command: &Command) -> Result<Outcome, Error> {
        let outcome = self.apply(command)?;
        if !outcome.change.is_empty()
            && self.done.len() > 1
            && let Some(more) = self.done.pop()
            && let Some(step) = self.done.last_mut()
        {
            // It holds the schematic from before both already.
            step.number = more.number;
        }
        Ok(outcome)
    }

    fn keep(&mut self, schematic: Schematic, change: &Change, name: &'static str) {
        if change.is_empty() {
            return;
        }
        self.steps += 1;
        self.undone.clear();
        self.done.push(Step {
            name,
            number: self.steps,
            schematic: std::mem::replace(&mut self.schematic, schematic),
        });
    }

    /// Goes by the state of the schematic: another one after every step, and the same one again when that step
    /// is undone. So it says whether there is anything to save.
    pub fn version(&self) -> u64 {
        self.done.last().map_or(0, |s| s.number)
    }

    /// Takes the last step back. `None` when there is none.
    pub fn undo(&mut self) -> Option<Change> {
        let step = self.done.pop()?;
        let (step, change) = self.cross(step);
        self.undone.push(step);
        Some(change)
    }

    /// Does the last step that was taken back again. `None` when there is none.
    pub fn redo(&mut self) -> Option<Change> {
        let step = self.undone.pop()?;
        let (step, change) = self.cross(step);
        self.done.push(step);
        Some(change)
    }

    fn cross(&mut self, mut step: Step) -> (Step, Change) {
        std::mem::swap(&mut self.schematic, &mut step.schematic);
        let change = Change::between(&step.schematic, &self.schematic);
        (step, change)
    }

    /// What an undo would take back, such as "Move".
    pub fn to_undo(&self) -> Option<&'static str> {
        self.done.last().map(|s| s.name)
    }

    pub fn to_redo(&self) -> Option<&'static str> {
        self.undone.last().map(|s| s.name)
    }

    /// What every step did, from the first to the last. Those that were taken back come after the others.
    pub fn labels(&self) -> impl Iterator<Item = &'static str> {
        self.done.iter().chain(self.undone.iter().rev()).map(|s| s.name)
    }

    /// How many steps the schematic is away from how it was at first.
    pub fn depth(&self) -> usize {
        self.done.len()
    }

    /// Goes back or forward until so many steps are done, as far as there are any.
    pub fn go_to(&mut self, depth: usize) -> Change {
        let from = self.schematic.clone();
        while self.depth() > depth && self.undo().is_some() {}
        while self.depth() < depth && self.redo().is_some() {}
        Change::between(&from, &self.schematic)
    }
}
