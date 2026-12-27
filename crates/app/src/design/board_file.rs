//! The file a board is from, and saving the board there.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use ecad_edit::Relayered;
use ecad_kicad::{BOARD_VERSION, LoadedBoard, Note, ProjectRules, Tree};
use ecad_model::{Board, CheckSettings, DesignSettings};
use ecad_rules::ItemId;
use serde::{Deserialize, Serialize};

use crate::design::{demands::Demands, project_file, rules_file::RulesFile, setup_file};

/// What a file is known by: when it was last written, and its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Stamp {
    written: SystemTime,
    pub length: u64,
}

impl Stamp {
    /// `None` when there is no such file, or the system does not say.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let about = fs::metadata(path).ok()?;
        Some(Self {
            written: about.modified().ok()?,
            length: about.len(),
        })
    }

    /// Whether the file was written before a moment.
    pub(super) fn is_before(&self, moment: SystemTime) -> bool {
        self.written < moment
    }
}

/// A board file as it was read. Every save writes it anew with what is different since.
pub(crate) struct BoardFile {
    pub path: PathBuf,
    /// What the file was known by when it was read.
    pub stamp: Stamp,
    /// The board was read from a recovery copy, so it is not what the file holds.
    pub is_restored: bool,
    /// Its copper areas were out of date when that copy was written.
    pub has_old_areas: bool,
    /// How many places were damaged and put right to read it.
    pub repairs: usize,
    /// The net classes, colours and limits in the project file beside it, as it was last read or written.
    in_project: Mutex<ProjectRules>,
    /// What it says of the checks, as it was last read or written.
    checks: Mutex<CheckSettings>,
    /// The project's own rules, some of which are of the nets of this board.
    pub rules: RulesFile,
    loaded: Arc<LoadedBoard>,
}

/// What became of a save.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Saving {
    /// It is saved. `elsewhere` says that KiCad has the file open as well.
    Done { stamp: Option<Stamp>, elsewhere: bool },
    /// Another program has written the file with this name meanwhile, so nothing was saved.
    ChangedOnDisk(String),
    /// Nothing was saved, for this reason.
    Failed(String),
}

impl BoardFile {
    /// `settings` is what was read from the other files of the project.
    pub(crate) fn new(path: PathBuf, loaded: LoadedBoard, stamp: Stamp, settings: &DesignSettings) -> Self {
        let rules = settings.custom_rules.clone();
        Self {
            checks: Mutex::new(settings.checks.clone()),
            rules: RulesFile::beside(&path, rules),
            path,
            stamp,
            is_restored: false,
            has_old_areas: false,
            repairs: loaded.tree.repairs().len(),
            in_project: Mutex::new(ProjectRules::of(&loaded.board)),
            loaded: Arc::new(loaded),
        }
    }

    /// The same file with the copper layers of `plan`, for the board as it is now. Nothing is written yet. Takes a
    /// while for a large board.
    pub(super) fn relayered(&self, board: &Board, plan: &Relayered) -> Result<Self, String> {
        let loaded = ecad_kicad::relayer(&self.loaded, board, &plan.copper, &plan.sheets, &self.path);
        Ok(self.read_again(Arc::new(loaded.map_err(|e| e.to_string())?)))
    }

    /// The same file as it was read again with other copper layers.
    pub(super) fn read_again(&self, loaded: Arc<LoadedBoard>) -> Self {
        Self {
            path: self.path.clone(),
            in_project: Mutex::new(self.in_project()),
            checks: Mutex::new(self.checks_in_file()),
            rules: RulesFile::beside(&self.path, self.rules.known()),
            loaded,
            ..*self
        }
    }

    /// What was read, which a draft needs to give its board other copper layers.
    pub(crate) fn loaded(&self) -> &Arc<LoadedBoard> {
        &self.loaded
    }

    /// What the project asks of the board, for the numbers that its things have in this file.
    pub(super) fn demands(&self, known: &Demands) -> Demands {
        known.for_board(&self.path, &self.loaded)
    }

    /// The board as it was read.
    pub(crate) fn board(&self) -> &Board {
        &self.loaded.board
    }

    /// The file as it was read, which holds the uuids of what the board has from it.
    pub(crate) fn tree(&self) -> &ecad_kicad::Tree {
        &self.loaded.tree
    }

    pub(crate) fn name(&self) -> String {
        name_of(&self.path)
    }

    /// Why it can never be saved, if it cannot.
    pub(crate) fn refuses(&self) -> Option<&'static str> {
        (self.loaded.tree.version() > BOARD_VERSION)
            .then_some("It was made by a newer version of KiCad. Saving it here could lose data.")
    }

    /// The file with the board as it is now. Takes a while for a large board.
    pub(crate) fn written(&self, board: &Board) -> Result<Tree, String> {
        ecad_kicad::write_board(&self.loaded, board).map_err(|e| e.to_string())
    }

    fn in_project(&self) -> ProjectRules {
        self.in_project.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn checks_in_file(&self) -> CheckSettings {
        self.checks.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// What the project file is to say of the checks, once the board is written as `made`.
    fn checks_of(&self, board: &Board, made: &Tree) -> Result<CheckSettings, String> {
        let named = ecad_kicad::name_exclusions(&self.loaded, board, made).map_err(|e| e.to_string())?;
        Ok(named.unwrap_or_else(|| self.checks_in_file()))
    }

    /// Whether the project file can say that a finding about these is accepted, which goes by uuids.
    pub(crate) fn can_accept(&self, board: &Board, items: &[ItemId]) -> bool {
        let mut found = items.iter().filter_map(|item| item.find(board));
        found.all(|item| self.loaded.has_uuid(item.whose()))
    }

    /// What a board that belongs to another file says of its checks, for the numbers that things have in this one.
    pub(super) fn checks_from(&self, old: &Self, board: &Board) -> Result<Option<Arc<CheckSettings>>, String> {
        self.loaded
            .check_settings_from(&old.loaded, board)
            .map_err(|e| e.to_string())
    }

    /// The project file beside it, and its text with the net classes, colours, limits and accepted findings of the board
    /// as it is now. `None` when it has them already.
    pub(crate) fn project_text(&self, board: &Board, made: &Tree) -> Result<Option<(PathBuf, String)>, String> {
        self.project_with(board, &self.checks_of(board, made)?)
    }

    fn project_with(&self, board: &Board, checks: &CheckSettings) -> Result<Option<(PathBuf, String)>, String> {
        let project = self.path.with_extension("kicad_pro");
        let rules = ProjectRules::of(board).text(&project, &self.in_project());
        let rules = rules.map_err(|e| e.to_string())?;
        let whole = ecad_kicad::check_settings_text(
            &project,
            ecad_kicad::ChecksOf::Board,
            rules.clone(),
            &self.checks_in_file(),
            checks,
        );
        let whole = whole.map_err(|e| e.to_string())?;
        Ok(whole.or(rules).map(|text| (project, text)))
    }

    /// Writes the net classes, colours, limits and accepted findings to the project file.
    fn save_project(&self, board: &Board, made: &Tree) -> Result<(), String> {
        let checks = self.checks_of(board, made)?;
        if let Some((project, text)) = self.project_with(board, &checks)? {
            ecad_kicad::write_project_text(&project, &text).map_err(|e| e.to_string())?;
        }
        *self.in_project.lock().unwrap_or_else(PoisonError::into_inner) = ProjectRules::of(board);
        *self.checks.lock().unwrap_or_else(PoisonError::into_inner) = checks;
        Ok(())
    }

    /// What was in the file and is not in the board, or not exactly.
    pub(crate) fn notes(&self) -> &[Note] {
        &self.loaded.notes
    }

    /// Writes the board to the file, and what that has no place for beside it. `known` is what the file was last known
    /// by, and without it whatever is there now is written over. Takes a while for a large board.
    pub(crate) fn save(&self, board: &Board, known: Option<Stamp>) -> Saving {
        if let Some(why) = self.refuses() {
            return Saving::Failed(why.into());
        }
        let made = match self.written(board) {
            Ok(made) => made,
            Err(why) => return Saving::Failed(why),
        };
        // Looked at as late as can be. A file that is gone is no reason to stop: there is nothing to lose.
        if known.is_some() && Stamp::of(&self.path).is_some_and(|now| known != Some(now)) {
            return Saving::ChangedOnDisk(self.name());
        }
        if known.is_some() && self.rules.unsaved(board).is_some() && self.rules.is_other_on_disk() {
            return Saving::ChangedOnDisk(name_of(&self.rules.path));
        }
        let beside = project_file::beside(&self.path);
        let written = project_file::text(board, &beside).and_then(|text| {
            let write = |text: Vec<u8>| project_file::write_whole(&text, &beside);
            text.map_or(Ok(()), write).map_err(|e| e.to_string())
        });
        if let Err(why) = written {
            return Saving::Failed(format!("Couldn't save the project file. {why}"));
        }
        if let Err(why) = setup_file::save_loads(board, &setup_file::beside(&self.path)) {
            return Saving::Failed(format!("Couldn't save the loads. {why}"));
        }
        if let Err(why) = self.rules.save(board) {
            return Saving::Failed(format!("Couldn't save the custom rules. {why}."));
        }
        if board.variants.list != self.loaded.board.variants.list {
            let project = self.path.with_extension("kicad_pro");
            if let Err(why) = ecad_kicad::write_project_variants(&project, &board.variants.list) {
                return Saving::Failed(format!("Couldn't save the variants. {why}"));
            }
        }
        if let Err(why) = self.save_project(board, &made) {
            return Saving::Failed(format!("Couldn't save the project settings. {why}"));
        }
        match ecad_kicad::save(&made, &self.path) {
            Ok(saved) => Saving::Done {
                stamp: Stamp::of(&self.path),
                elsewhere: saved.lock.is_some(),
            },
            Err(e) => Saving::Failed(e.to_string()),
        }
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
