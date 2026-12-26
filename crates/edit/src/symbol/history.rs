//! The steps that were done to a symbol, to undo and redo.

use std::sync::Arc;

use ecad_model::SymbolDef;

use super::{Command, Item, Outcome};
use crate::{Error, steps::Steps};

/// A symbol and every step that led to it.
#[derive(Clone, Debug)]
pub struct History {
    steps: Steps<SymbolDef>,
}

impl History {
    pub fn new(symbol: SymbolDef) -> Self {
        Self {
            steps: Steps::new(symbol),
        }
    }

    pub fn symbol(&self) -> &Arc<SymbolDef> {
        self.steps.now()
    }

    /// The number of the last step that is done, or 0. The symbol is as saved when this is what it was then.
    pub fn version(&self) -> u64 {
        self.steps.version()
    }

    /// Makes a step of a command, and gives what to select after it. Undone steps are dropped.
    pub fn apply(&mut self, command: &Command) -> Result<Vec<Item>, Error> {
        let Outcome { symbol, selected } = command.on(self.symbol())?;
        self.steps.push(command.name(), symbol);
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
