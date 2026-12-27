//! A copy of the design that actions are tried on, one after the other. The design it was made from stays as it is until
//! someone takes the copy over.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::{Command, History, schematic};
use ecad_fill::Control;
use ecad_model::{Board, DesignSettings, NetId, Nm, Schematic};
use ecad_parts::Libraries;
use ecad_route::{Watch, World};
use serde_json::Value;

use crate::{Done, Kind, Run, given::Given, words, world_of};

/// What a draft begins from.
#[derive(Clone, Default)]
pub struct Start {
    pub board: Board,
    /// As a history has it, so that what an action leaves alone stays the very same.
    pub schematic: Schematic,
    pub settings: DesignSettings,
    pub libraries: Arc<Libraries>,
}

/// The copy, with every action taken on it.
pub struct Draft {
    from: Start,
    sheets: schematic::History,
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
    /// How many steps there were on the board and on the schematic before it.
    depth: (usize, usize),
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
    /// A copy of a design. An error says why its rules can't be read.
    pub fn new(from: Start) -> Result<Self, String> {
        let world = world_of(&from.board, &from.settings);
        if !world.rules().problems().is_empty() {
            return Err("The custom rules file has errors. Fix them first.".into());
        }
        Ok(Self {
            sheets: schematic::History::new(from.schematic.clone()),
            history: History::new(from.board.clone()),
            from,
            world,
            steps: Vec::new(),
        })
    }

    /// The design it was made from.
    pub fn from(&self) -> &Start {
        &self.from
    }

    /// The schematic as it is now.
    pub fn schematic(&self) -> &Schematic {
        self.sheets.schematic()
    }

    /// Whether anything was done on the sheets.
    pub fn is_on_sheets(&self) -> bool {
        self.sheets.depth() > 0
    }

    /// The copy as it is now, with its areas filled.
    pub fn board(&self) -> &Board {
        self.world.board()
    }

    /// All that was done on the board, for the one it was made from. Each is for the board after the one before.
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
        let action = kind.read(&Given {
            board: self.board(),
            schematic: self.schematic(),
            libraries: &self.from.libraries,
            settings: &self.from.settings,
            given,
        })?;
        let run = Run {
            world: &self.world,
            schematic: self.schematic(),
            watch,
            length: &words::mm,
        };
        let done = action.run(&run)?;
        let depth = self.depth();
        if let Err(why) = self.carry_out(&done) {
            self.go_back_to(depth);
            return Err(why);
        }
        if self.depth() == depth {
            return Ok(done);
        }
        let world = match self.history.depth() == depth.0 {
            true => Some(self.world.clone()),
            false => self.filled(watch),
        };
        let Some(world) = world else {
            self.go_back_to(depth);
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

    fn carry_out(&mut self, done: &Done) -> Result<(), String> {
        for command in &done.commands {
            self.history.apply(command).map_err(|why| why.to_string())?;
        }
        for command in &done.on_sheets {
            self.sheets.apply(command).map_err(|why| why.to_string())?;
        }
        Ok(())
    }

    fn depth(&self) -> (usize, usize) {
        (self.history.depth(), self.sheets.depth())
    }

    fn go_back_to(&mut self, (board, sheets): (usize, usize)) {
        self.history.go_to(board);
        self.sheets.go_to(sheets);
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
        self.go_back_to(step.depth);
        self.world = step.world.clone();
        Some(step)
    }

    /// The same actions on a design that has changed since. An error says which can't be done there.
    pub fn again(&self, from: Start, watch: Watch) -> Result<Self, String> {
        let mut again = Self::new(from)?;
        for step in &self.steps {
            let taken = again.take(step.kind, &step.given, watch);
            taken.map_err(|why| format!("{}: {why}", step.kind.name))?;
        }
        Ok(again)
    }
}
