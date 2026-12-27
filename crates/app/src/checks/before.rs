//! Both sets of checks run at once for work that waits on them, such as an output set that is checked before its
//! files are made. What they find fills the tables as any other run does.

use std::sync::{Arc, Mutex};

use ecad_check::drc::Progress;
use ecad_kicad::FootprintFiles;
use ecad_model::Board;
use ecad_nets::Nets;
use gpui::Context;

use super::{Set, board, finding::Findings, schematic};
use crate::{design::Design, workspace::Workspace};

/// What both sets need, taken from the design as it is when they are asked for.
pub(crate) struct Before {
    design: Arc<Design>,
    files: Arc<Mutex<FootprintFiles>>,
    /// How far the board checks are, and the way to stop them.
    pub progress: Arc<Progress>,
}

/// What each set found, with what it could not check. `None` for a set there was nothing for.
pub(crate) struct Found {
    /// The board and the nets of the schematic as they were checked.
    of: (Board, Arc<Nets>),
    board: Option<Came>,
    schematic: Option<Came>,
}

impl Before {
    pub(crate) fn design(&self) -> &Design {
        &self.design
    }

    /// The same for another design, stopped together with this one.
    pub(crate) fn of_design(&self, design: Arc<Design>) -> Self {
        Self {
            design,
            files: self.files.clone(),
            progress: self.progress.clone(),
        }
    }

    /// The same once more, stopped by itself.
    pub(crate) fn afresh(&self) -> Self {
        Self {
            progress: Arc::default(),
            ..self.of_design(self.design.clone())
        }
    }

    /// Runs the checks of the board alone. `None` when they were stopped.
    pub(crate) fn run_on_board(&self) -> Option<Came> {
        Some(match &self.design.demands.board {
            Ok(settings) => Ok(board::check(&self.design, settings, None, &self.files, &self.progress).found?),
            Err(why) => Err(why.clone()),
        })
    }

    /// Runs both sets. `None` when it was stopped.
    pub(crate) fn run(&self) -> Option<Found> {
        let design = &self.design;
        let mut found = Found {
            of: (design.board.clone(), design.nets.clone()),
            board: None,
            schematic: None,
        };
        if design.has_board {
            found.board = Some(self.run_on_board()?);
        }
        if !design.schematic.instances.is_empty() {
            found.schematic = Some(self.run_on_sheets());
        }
        Some(found)
    }

    /// Runs the checks of the schematic alone.
    pub(crate) fn run_on_sheets(&self) -> Came {
        let settings = self.design.demands.schematic.as_ref().map_err(Clone::clone)?;
        let (libraries, mut missed) = schematic::libraries(&self.design);
        missed.extend(schematic::not_built(&self.design.schematic.check_settings));
        Ok((schematic::check(&self.design, settings, libraries.as_ref()), missed))
    }
}

/// What a set found and what it couldn't check, or why it couldn't run.
pub(crate) type Came = Result<(Findings, Vec<String>), String>;

impl Found {
    /// What a set found. `None` if there was nothing for it.
    pub(crate) fn of(&self, set: Set) -> Option<&Came> {
        match set {
            Set::Board => self.board.as_ref(),
            Set::Schematic => self.schematic.as_ref(),
        }
    }

    /// How many errors were found, and why the checks could not run if they could not.
    pub(crate) fn errors(&self) -> Result<usize, String> {
        let mut errors = 0;
        for found in [&self.board, &self.schematic].into_iter().flatten() {
            errors += found.as_ref().map_err(Clone::clone)?.0.errors;
        }
        Ok(errors)
    }
}

impl Workspace {
    /// What both sets of checks need, to run away from the window.
    pub(crate) fn before(&self) -> Before {
        Before {
            design: self.design.clone(),
            files: self.checks.footprint_files(),
            progress: Arc::default(),
        }
    }

    /// Puts what was found into the tables.
    pub(crate) fn take_found(&mut self, found: Found, cx: &mut Context<Self>) {
        let found_of = found.of;
        for (set, found) in [(Set::Board, found.board), (Set::Schematic, found.schematic)] {
            if let Some(found) = found {
                if set == Set::Board {
                    let (board, nets) = found_of.clone();
                    (self.checks.board, self.checks.compared) = (Some(board), Some(nets));
                }
                self.checks_ended(set, found, cx);
            }
        }
    }
}
