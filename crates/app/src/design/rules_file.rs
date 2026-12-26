//! KiCad's file with the project's own rules. It is read with the settings of the project, and written only when its
//! rules were changed here.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use ecad_model::Board;

use crate::design::project_file;

pub(crate) const ENDING: &str = "kicad_dru";

/// What the file says once all of its rules are gone.
const NO_RULES: &str = "(version 1)\n";

pub(crate) struct RulesFile {
    pub path: PathBuf,
    /// What it said when it was last read or written here. `None` when there was no file.
    known: Mutex<Option<Arc<str>>>,
}

impl RulesFile {
    /// The one beside a board, with what was read from it.
    pub(super) fn beside(board: &Path, known: Option<Arc<str>>) -> Self {
        Self {
            path: board.with_extension(ENDING),
            known: Mutex::new(known),
        }
    }

    pub(super) fn known(&self) -> Option<Arc<str>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// What is to be written for a board. `None` when the file says that already.
    pub(crate) fn unsaved(&self, board: &Board) -> Option<Arc<str>> {
        let known = self.known();
        let text = board.custom_rules.clone().unwrap_or(NO_RULES.into());
        // A board without rules needs no file, and none again where the file says so.
        (board.custom_rules != known && known.as_ref() != Some(&text)).then_some(text)
    }

    /// Whether another program has written it since.
    pub(super) fn is_other_on_disk(&self) -> bool {
        match text_of(&self.path) {
            Ok(now) => now != self.known(),
            // Then writing it fails as well, and says why.
            Err(_) => false,
        }
    }

    /// Writes the rules of a board if they are not in the file. What it said before is kept beside it, as KiCad does.
    pub(super) fn save(&self, board: &Board) -> io::Result<()> {
        let Some(text) = self.unsaved(board) else { return Ok(()) };
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        match fs::copy(&self.path, self.path.with_file_name(format!("{name}-bak"))) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        project_file::write_whole(text.as_bytes(), &self.path)?;
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) = board.custom_rules.clone().or(Some(text));
        Ok(())
    }
}

/// The text of a rule file. `None` when there is none.
pub(super) fn text_of(path: &Path) -> io::Result<Option<Arc<str>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
