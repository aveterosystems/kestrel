//! A copy of the board that actions are tried on, one after the other. The board it was made from stays as it is until
//! someone takes the copy over.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::{Command, History};
use ecad_fill::Control;
use ecad_model::{Board, DesignSettings, NetId, Nm};
use ecad_route::{Watch, World};
use serde_json::Value;

use crate::{Done, Kind, Run, words, world_of};

/// The copy, with every action taken on it.
pub struct Draft {
    settings: DesignSettings,
    base: Board,
    /// The copy, whose areas keep their old copper, as whoever takes the steps over fills them.
    history: History,
    /// The same with its areas filled, which is what the next action works on.
    world: Arc<World>,
    steps: Vec<Taken>,
}

/// An action that was taken on a draft.
pub struct Taken {
    pub kind: &'static Kind,
    /// What it was given, to take it again on another board.
    pub given: Value,
    /// What came of it.
    pub said: String,
    commands: Vec<Command>,
    /// What there was before it.
    depth: usize,
    world: Arc<World>,
}

/// How much is laid on a board, and what is left to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// Connections still to be made.
    pub open: usize,
    pub tracks: Nm,
    pub vias: usize,
}

impl Size {
    pub fn of(board: &Board) -> Self {
        let connections = Connectivity::new(board);
        let nets = (1..board.nets.len()).map(|n| NetId(n as _));
        Self {
            open: connections.missing(),
            tracks: nets.map(|net| connections.length_of(net).tracks).sum(),
            vias: board.vias.len(),
        }
    }
}

impl Draft {
    /// A copy of a board. An error says why its rules can't be read.
    pub fn new(board: Board, settings: DesignSettings) -> Result<Self, String> {
        let world = world_of(&board, &settings);
        if !world.rules().problems().is_empty() {
            return Err("The custom rules file has errors. Fix them first.".into());
        }
        Ok(Self {
            settings,
            base: board.clone(),
            history: History::new(board),
            world,
            steps: Vec::new(),
        })
    }

    /// The board it was made from.
    pub fn base(&self) -> &Board {
        &self.base
    }

    /// The copy as it is now, with its areas filled.
    pub fn board(&self) -> &Board {
        self.world.board()
    }

    /// All that was done, for the board it was made from. Each is for the board after the one before.
    pub fn commands(&self) -> Vec<Command> {
        self.steps
            .iter()
            .flat_map(|step| step.commands.iter().cloned())
            .collect()
    }

    pub fn steps(&self) -> &[Taken] {
        &self.steps
    }

    /// Takes an action. When it can't be done the copy stays as it was. One that changes nothing is no step.
    pub fn take(&mut self, kind: &'static Kind, given: &Value, watch: Watch) -> Result<Done, String> {
        let action = kind.read(self.board(), &self.settings, given)?;
        let run = Run {
            world: &self.world,
            watch,
            length: &words::mm,
        };
        let done = action.run(&run)?;
        let depth = self.history.depth();
        for command in &done.commands {
            if let Err(why) = self.history.apply(command) {
                self.history.go_to(depth);
                return Err(why.to_string());
            }
        }
        if self.history.depth() == depth {
            return Ok(done);
        }
        let Some(world) = self.filled(watch) else {
            self.history.go_to(depth);
            return Err("Stopped. Nothing was changed.".into());
        };
        self.steps.push(Taken {
            kind,
            given: given.clone(),
            said: done.said.clone(),
            commands: done.commands.clone(),
            depth,
            world: std::mem::replace(&mut self.world, world),
        });
        Ok(done)
    }

    /// The copy as the router sees it, with its areas filled. `None` when it was stopped.
    fn filled(&self, watch: Watch) -> Option<Arc<World>> {
        let rules = self.world.rules().after(self.history.board());
        let control = Control {
            stop: watch.stop,
            progress: None,
        };
        let mut board = self.history.board().clone();
        let filled = ecad_fill::fill(rules, &control)?;
        filled.put_into(&mut board, &filled.areas());
        Some(Arc::new(World::new(Arc::new(filled.rules().after(&board)))))
    }

    /// Takes the last action back, and says which that was.
    pub fn undo(&mut self) -> Option<Taken> {
        let step = self.steps.pop()?;
        self.history.go_to(step.depth);
        self.world = step.world.clone();
        Some(step)
    }

    /// The same actions on a board that has changed since. An error says which can't be done there.
    pub fn again(&self, board: Board, watch: Watch) -> Result<Self, String> {
        let mut again = Self::new(board, self.settings.clone())?;
        for step in &self.steps {
            let taken = again.take(step.kind, &step.given, watch);
            taken.map_err(|why| format!("{}: {why}", step.kind.name))?;
        }
        Ok(again)
    }
}
