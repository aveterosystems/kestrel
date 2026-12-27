//! A copy of the design that actions are tried on, one after the other. The design it was made from stays as it is until
//! someone takes the copy over.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::{Command, History, Relayered, schematic};
use ecad_model::{Board, DesignSettings, NetId, Nm, Schematic};
use ecad_parts::{Libraries, MadeParts};
use ecad_route::World;
use serde_json::Value;

use crate::{BoardFile, Done, Kind, Layered, Run, Watch, given::Given, ground::filled, words, world_of};

/// What a draft begins from.
#[derive(Clone, Default)]
pub struct Start {
    pub board: Board,
    /// As a history has it, so that what an action leaves alone stays the very same.
    pub schematic: Schematic,
    pub settings: DesignSettings,
    pub libraries: Arc<Libraries>,
    /// Where the board is from. Without it the number of its layers stays.
    pub file: Option<BoardFile>,
}

/// The copy, with every action taken on it.
pub struct Draft {
    from: Start,
    sheets: schematic::History,
    /// The copy, whose areas keep their old copper, as whoever takes the steps over fills them.
    history: History,
    /// The same with its areas filled, which is what the next action works on.
    world: Arc<World>,
    /// Once the board has other copper layers than it began with.
    layered: Option<Arc<Layered>>,
    /// Those it began with, and the parts that were made since.
    libraries: Arc<Libraries>,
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
    /// What there was before it.
    world: Arc<World>,
    layered: Option<Arc<Layered>>,
    libraries: Arc<Libraries>,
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
            libraries: from.libraries.clone(),
            from,
            world,
            layered: None,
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

    /// The libraries, with the parts that were made for this copy.
    pub fn libraries(&self) -> &Arc<Libraries> {
        &self.libraries
    }

    /// Symbols and footprints that were made. They are in no file yet.
    pub fn made(&self) -> &MadeParts {
        self.libraries.made()
    }

    /// The copy as it is now, with its areas filled.
    pub fn board(&self) -> &Board {
        self.world.board()
    }

    /// What goes with the board once it has other copper layers. It is no copy of the one it was made from any more, so
    /// it can only be taken over as a whole.
    pub fn layered(&self) -> Option<&Arc<Layered>> {
        self.layered.as_ref()
    }

    fn settings(&self) -> &DesignSettings {
        self.layered
            .as_ref()
            .map_or(&self.from.settings, |layered| &layered.settings)
    }

    /// All that was done on the board, for the one it was made from. Each is for the board after the one before, and
    /// they are of use only while it has [the same layers](Self::layered).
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
            libraries: &self.libraries,
            settings: self.settings(),
            given,
        })?;
        let run = Run {
            world: &self.world,
            schematic: self.schematic(),
            watch,
            length: &words::mm,
        };
        let done = action.run(&run)?;
        let (depth, layered) = (self.depth(), self.layered.clone());
        if let Err(why) = self.carry_out(&done) {
            self.go_back_to(depth, layered);
            return Err(why);
        }
        if self.depth() == depth && done.made.is_empty() {
            return Ok(done);
        }
        let world = match self.history.depth() == depth.0 {
            true => Some(self.world.clone()),
            false => self.filled(done.relayered.is_some(), watch),
        };
        let Some(world) = world else {
            self.go_back_to(depth, layered);
            return Err("Stopped. Nothing was changed.".into());
        };
        let libraries = self.libraries.clone();
        if !done.made.is_empty() {
            let mut made = libraries.made().clone();
            done.made.iter().for_each(|part| made.put(part.clone()));
            self.libraries = Arc::new(self.from.libraries.with(made));
        }
        self.steps.push(Taken {
            kind,
            given: given.clone(),
            said: done.said.clone(),
            commands: done.commands.clone(),
            depth,
            world: std::mem::replace(&mut self.world, world),
            layered,
            libraries,
        });
        Ok(done)
    }

    fn carry_out(&mut self, done: &Done) -> Result<(), String> {
        for command in &done.commands {
            self.history.apply(command).map_err(|why| why.to_string())?;
        }
        if let Some(plan) = &done.relayered {
            self.relayer(plan)?;
        }
        for command in &done.on_sheets {
            self.sheets.apply(command).map_err(|why| why.to_string())?;
        }
        Ok(())
    }

    fn relayer(&mut self, plan: &Relayered) -> Result<(), String> {
        let file = self
            .layered
            .as_ref()
            .map(|layered| &layered.file)
            .or(self.from.file.as_ref());
        let file = file.ok_or("The layers of a board without a file can't be changed.")?;
        let names = self.layered.as_ref().map(|layered| &layered.names);
        let (board, layered) = file.relayered(self.history.board(), plan, self.settings(), names)?;
        self.history.replace(board, false, "Set layers");
        self.layered = Some(Arc::new(layered));
        Ok(())
    }

    fn depth(&self) -> (usize, usize) {
        (self.history.depth(), self.sheets.depth())
    }

    fn go_back_to(&mut self, (board, sheets): (usize, usize), layered: Option<Arc<Layered>>) {
        self.layered = layered;
        self.history.go_to(board);
        self.sheets.go_to(sheets);
    }

    /// The copy as the router sees it, with its areas filled. The rules are read again for other layers. `None` when it
    /// was stopped.
    fn filled(&self, has_other_layers: bool, watch: Watch) -> Option<Arc<World>> {
        let board = self.history.board();
        match has_other_layers {
            true => filled(world_of(board, self.settings()).rules(), board, watch),
            false => filled(self.world.rules(), board, watch),
        }
    }

    /// Takes the last action back, and says which that was.
    pub fn undo(&mut self) -> Option<Taken> {
        let step = self.steps.pop()?;
        self.go_back_to(step.depth, step.layered.clone());
        self.world = step.world.clone();
        self.libraries = step.libraries.clone();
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
