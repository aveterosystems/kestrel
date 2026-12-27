//! What is kept of a project for the opening screen, from when it was last open.

use std::{path::PathBuf, time::SystemTime};

use serde::{Deserialize, Serialize};

use crate::{
    PROJECT_ENDING,
    checks::{Set, State},
    design::board_file::Stamp,
    workspace::Workspace,
};

/// What is remembered of one project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Glance {
    pub opened: Option<SystemTime>,
    /// The name of the picture of its board.
    pub picture: Option<String>,
    pub standing: Option<Standing>,
}

/// How a project stood when it was left, with nothing unsaved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Standing {
    /// Its files, with what each was known by. With any of them changed since, the rest means nothing.
    pub(super) files: Vec<(PathBuf, Option<Stamp>)>,
    pub to_route: Option<usize>,
    /// Errors and warnings on the board and in the schematic.
    pub board: Option<[usize; 2]>,
    pub schematic: Option<[usize; 2]>,
    pub heat: Option<String>,
}

impl Standing {
    /// Whether the files are still what this is about.
    pub(super) fn is_current(&self) -> bool {
        self.files.iter().all(|(path, stamp)| Stamp::of(path) == *stamp)
    }

    /// The same, with what was not worked out this time from before, if that is about the same files.
    fn or(self, before: Option<Self>) -> Self {
        let Some(before) = before.filter(|before| before.files == self.files) else {
            return self;
        };
        Self {
            files: self.files,
            to_route: self.to_route.or(before.to_route),
            board: self.board.or(before.board),
            schematic: self.schematic.or(before.schematic),
            heat: self.heat.or(before.heat),
        }
    }
}

impl Workspace {
    /// Remembers how the open project stands, before it is left. What is not saved is nobody's to come back to.
    pub(crate) fn keep_glance(&mut self) {
        if self.has_changes() {
            return;
        }
        let now = self.standing();
        let glance = self.file.as_ref().and_then(|file| self.settings.glances.get_mut(file));
        if let Some(glance) = glance {
            glance.standing = Some(now.or(glance.standing.take()));
        }
    }

    fn standing(&self) -> Standing {
        Standing {
            files: self.files_as_known(),
            to_route: self
                .current_connections()
                .filter(|_| self.design.has_board)
                .map(|found| found.missing),
            board: self.counts(Set::Board),
            schematic: self.counts(Set::Schematic),
            heat: self.hottest(),
        }
    }

    /// The files of the project, as they were read or last written here.
    fn files_as_known(&self) -> Vec<(PathBuf, Option<Stamp>)> {
        let Some(file) = &self.file else { return vec![] };
        let board = self
            .design
            .file
            .as_ref()
            .map(|board| (board.path.clone(), self.editing.known));
        let beside = ["kicad_pro", "kicad_dru", PROJECT_ENDING, "simulation.json"].map(|ending| {
            let path = file.with_extension(ending);
            let stamp = Stamp::of(&path);
            (path, stamp)
        });
        let sheets = self.design.sheet_files.list().iter().cloned();
        board.into_iter().chain(sheets).chain(beside).collect()
    }

    /// Errors and warnings of a set of checks that is about the design as it is. Finding nothing counts only when
    /// everything was checked.
    fn counts(&self, set: Set) -> Option<[usize; 2]> {
        let checking = self.checks.of(set);
        let is_now = matches!(checking.state, State::Done) && !self.is_out_of_date(set);
        let found = checking.findings.as_ref().filter(|_| is_now)?;
        let counts = [found.errors, found.warnings];
        (counts != [0, 0] || self.not_checked(set).is_empty()).then_some(counts)
    }
}
