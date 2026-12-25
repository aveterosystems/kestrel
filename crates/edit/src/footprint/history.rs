//! The steps that were done to a footprint, to undo and redo.

use std::sync::Arc;

use ecad_model::{Footprint, Layer};

use super::{Command, Item, Outcome};
use crate::Error;

/// A footprint and every step that led to it.
#[derive(Clone, Debug)]
pub struct History {
    layers: Arc<Vec<Layer>>,
    /// The footprint as it was opened, then after each step.
    states: Vec<Arc<Footprint>>,
    /// The name and number of each step.
    steps: Vec<(&'static str, u64)>,
    /// How many steps are done. The rest were undone and can be redone.
    done: usize,
    next: u64,
}

impl History {
    /// A footprint read for these layers.
    pub fn new(footprint: Footprint, layers: Arc<Vec<Layer>>) -> Self {
        Self {
            layers,
            states: vec![Arc::new(footprint)],
            steps: vec![],
            done: 0,
            next: 1,
        }
    }

    pub fn footprint(&self) -> &Arc<Footprint> {
        &self.states[self.done]
    }

    pub fn layers(&self) -> &Arc<Vec<Layer>> {
        &self.layers
    }

    /// The number of the last step that is done, or 0. The footprint is as saved when this is what it was then.
    pub fn version(&self) -> u64 {
        self.done.checked_sub(1).map_or(0, |last| self.steps[last].1)
    }

    /// Makes a step of a command, and gives what to select after it. Undone steps are dropped.
    pub fn apply(&mut self, command: &Command) -> Result<Vec<Item>, Error> {
        let Outcome { footprint, selected } = command.on(self.footprint(), &self.layers)?;
        if footprint == **self.footprint() {
            return Ok(selected);
        }
        self.states.truncate(self.done + 1);
        self.steps.truncate(self.done);
        self.states.push(Arc::new(footprint));
        self.steps.push((command.name(), self.next));
        self.next += 1;
        self.done += 1;
        Ok(selected)
    }

    /// The name of the step that undo would take back.
    pub fn to_undo(&self) -> Option<&'static str> {
        self.done.checked_sub(1).map(|last| self.steps[last].0)
    }

    pub fn to_redo(&self) -> Option<&'static str> {
        self.steps.get(self.done).map(|step| step.0)
    }

    /// Takes back the last step. False when there is none.
    pub fn undo(&mut self) -> bool {
        let can = self.done > 0;
        self.done -= usize::from(can);
        can
    }

    pub fn redo(&mut self) -> bool {
        let can = self.done < self.steps.len();
        self.done += usize::from(can);
        can
    }
}
