//! The steps that were done to a footprint, to undo and redo.

use std::sync::Arc;

use ecad_model::{Footprint, Layer};

use super::{Command, Item, Outcome};
use crate::{Error, steps::Steps};

/// A footprint and every step that led to it.
#[derive(Clone, Debug)]
pub struct History {
    layers: Arc<Vec<Layer>>,
    steps: Steps<Footprint>,
}

impl History {
    /// A footprint read for these layers.
    pub fn new(footprint: Footprint, layers: Arc<Vec<Layer>>) -> Self {
        Self {
            layers,
            steps: Steps::new(footprint),
        }
    }

    pub fn footprint(&self) -> &Arc<Footprint> {
        self.steps.now()
    }

    pub fn layers(&self) -> &Arc<Vec<Layer>> {
        &self.layers
    }

    /// The number of the last step that is done, or 0. The footprint is as saved when this is what it was then.
    pub fn version(&self) -> u64 {
        self.steps.version()
    }

    /// Makes a step of a command, and gives what to select after it. Undone steps are dropped.
    pub fn apply(&mut self, command: &Command) -> Result<Vec<Item>, Error> {
        let Outcome { footprint, selected } = command.on(self.footprint(), &self.layers)?;
        self.steps.push(command.name(), footprint);
        Ok(selected)
    }

    /// The name of the step that undo would take back.
    pub fn to_undo(&self) -> Option<&'static str> {
        self.steps.to_undo()
    }

    pub fn to_redo(&self) -> Option<&'static str> {
        self.steps.to_redo()
    }

    /// Takes back the last step. False when there is none.
    pub fn undo(&mut self) -> bool {
        self.steps.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.steps.redo()
    }
}
