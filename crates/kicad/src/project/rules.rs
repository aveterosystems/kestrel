//! What a board and its project file both hold: net classes, the colours of nets, and limits.

use std::path::Path;
use std::sync::Arc;

use ecad_model::{Board, Limits, NetSettings};

use super::{Project, limits, open_project, write};
use crate::Error;
use crate::json_text::JsonText;
use crate::save::write_over;
use crate::write::project_settings;

/// What a board has from its project file, and gives back to it when it is saved.
#[derive(Clone, Debug, Default)]
pub struct ProjectRules {
    pub nets: Arc<NetSettings>,
    /// Those for solder mask and paste are in the board's own file.
    pub limits: Arc<Limits>,
}

impl ProjectRules {
    pub fn of(board: &Board) -> Self {
        Self {
            nets: board.net_settings.clone(),
            limits: board.limits.clone(),
        }
    }

    /// Those of a project file. They are the usual ones if there is no such file or it can't be read, which
    /// [`load_schematic`](crate::load_schematic) notes.
    pub fn read(path: &Path) -> Self {
        let project = Project::read(path).ok().flatten().unwrap_or_default();
        Self {
            nets: Arc::new(project.nets),
            limits: Arc::new(project.limits),
        }
    }

    /// Writes what is different from `old` into the project file. `old` is what the file held when it was last read or
    /// written. Where there is no file, one is made that holds all of it.
    pub fn write(&self, path: &Path, old: &Self) -> Result<(), Error> {
        match self.text(path, old)? {
            Some(text) => write_over(path, text.as_bytes()),
            None => Ok(()),
        }
    }

    /// The text that [`write`](Self::write) writes, or `None` when nothing is different.
    pub fn text(&self, path: &Path, old: &Self) -> Result<Option<String>, Error> {
        if self.nets == old.nets && old.limits.with(&self.limits) == *old.limits {
            return Ok(None);
        }
        let usual = Self::default();
        let (mut text, old) = match open_project(path)? {
            Some(text) => (text, old),
            None => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let text = JsonText::new(project_settings(&name));
                (text.map_err(|e| Error::file(path, e.into()))?, &usual)
            }
        };
        limits::write(&mut text, &old.limits, &self.limits);
        if self.nets != old.nets {
            text = write::with_nets(text, &old.nets, &self.nets);
        }
        Ok(Some(text.into_text()))
    }
}
