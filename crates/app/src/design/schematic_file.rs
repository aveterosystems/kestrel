//! The files a schematic is from, and saving the schematic there.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use ecad_kicad::{ChecksOf, LoadedSchematic, SCHEMATIC_VERSION, SheetFile, Tree};
use ecad_model::{CheckSettings, Exclusion, Schematic, WireHops};

use crate::design::{
    board_file::{Saving, Stamp},
    sheet_files::SheetFiles,
};

/// The files of a schematic as they were read. Every save starts from them, and writes those that are different.
pub(crate) struct SchematicFile {
    loaded: LoadedSchematic,
    /// What was read from a recovery copy, so it is not what the files hold.
    pub restored: BTreeSet<PathBuf>,
    /// How many places were damaged and put right to read them.
    pub repairs: usize,
    /// What the project file beside it says, as it was last read or written.
    in_project: Mutex<InProject>,
}

/// What the project file holds of a schematic.
#[derive(Clone)]
struct InProject {
    checks: CheckSettings,
    wire_hops: WireHops,
}

impl SchematicFile {
    pub(crate) fn new(loaded: LoadedSchematic, restored: BTreeSet<PathBuf>) -> Self {
        Self {
            repairs: loaded.files.iter().map(|file| file.tree.repairs().len()).sum(),
            in_project: Mutex::new(InProject {
                checks: (*loaded.schematic.check_settings).clone(),
                wire_hops: loaded.schematic.wire_hops,
            }),
            loaded,
            restored,
        }
    }

    /// Whether a new sheet can have a file with this name, relative to the project.
    pub(crate) fn has_room_for(&self, file: &str) -> bool {
        ecad_kicad::new_sheet_path(&self.loaded, file).is_ok()
    }

    /// Whether the project file can say that a finding is accepted, which goes by uuids.
    pub(crate) fn can_accept(&self, schematic: &Schematic, finding: &Exclusion) -> bool {
        let mut items = finding.items.iter();
        items.all(|item| self.loaded.has_uuid(schematic, item))
    }

    /// The name of the top sheet's file, which stands for all of them.
    pub(crate) fn name(&self) -> String {
        self.loaded
            .files
            .first()
            .map_or(String::new(), |file| name_of(&file.path))
    }

    /// Why it can never be saved, if it cannot.
    pub(crate) fn refuses(&self) -> Option<&'static str> {
        let is_newer = |file: &SheetFile| file.tree.version() > SCHEMATIC_VERSION;
        let any = self.loaded.files.iter().any(is_newer);
        any.then_some("It was made by a newer version of KiCad. Saving it here could lose data.")
    }

    /// The texts of the files that are not on disk as the schematic has them now. `written` are those that are not
    /// as they were read any more. Those of sheets come before those they stand in, so that no file ever names one
    /// that is not there yet.
    pub(crate) fn texts(
        &self,
        schematic: &Schematic,
        written: &BTreeSet<PathBuf>,
    ) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
        let text = |path: &PathBuf, tree: &Tree| {
            let text = tree.to_bytes();
            let is_there = fs::read(path).is_ok_and(|there| there == *text);
            (!is_there).then(|| (path.clone(), text.into_owned()))
        };
        let differs = self.differs(schematic)?;
        let is_back = |file: &&SheetFile| written.contains(&file.path) && !differs.iter().any(|d| d.path == file.path);
        let back = self.loaded.files.iter().filter(is_back);
        let all = differs.iter().chain(back).rev();
        Ok(all.filter_map(|file| text(&file.path, &file.tree)).collect())
    }

    /// The files that are not as they were read.
    fn differs(&self, schematic: &Schematic) -> Result<Vec<SheetFile>, String> {
        ecad_kicad::write_schematic(&self.loaded, schematic).map_err(|e| e.to_string())
    }

    /// The project file, and what it is to say. `None` for a schematic that has no file.
    fn for_project(&self, schematic: &Schematic) -> Result<Option<(PathBuf, InProject)>, String> {
        let Some(top) = self.loaded.files.first() else {
            return Ok(None);
        };
        let checks = match schematic.check_settings.exclusions.iter().all(|e| e.written.is_some()) {
            true => (*schematic.check_settings).clone(),
            false => ecad_kicad::name_sheet_exclusions(&self.loaded, schematic, &self.differs(schematic)?)
                .map_err(|e| e.to_string())?,
        };
        let wire_hops = schematic.wire_hops;
        Ok(Some((
            top.path.with_extension("kicad_pro"),
            InProject { checks, wire_hops },
        )))
    }

    fn in_project(&self) -> InProject {
        self.in_project.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The project file and its text with the accepted findings of the schematic as it is now, and how its wires cross. `text` is what it is to
    /// hold already, if that is not what is on disk. `None` when it has them.
    pub(crate) fn project_text(
        &self,
        schematic: &Schematic,
        text: impl FnOnce(&Path) -> Option<String>,
    ) -> Result<Option<(PathBuf, String)>, String> {
        let Some((path, new)) = self.for_project(schematic)? else {
            return Ok(None);
        };
        self.project_with(&path, text(&path), &new)
    }

    fn project_with(
        &self,
        path: &Path,
        text: Option<String>,
        new: &InProject,
    ) -> Result<Option<(PathBuf, String)>, String> {
        let old = self.in_project();
        let judged = ecad_kicad::check_settings_text(path, ChecksOf::Schematic, text.clone(), &old.checks, &new.checks);
        let mut now = judged.map_err(|e| e.to_string())?;
        if old.wire_hops != new.wire_hops {
            let hopped = ecad_kicad::wire_hops_text(path, now.or(text), new.wire_hops);
            now = Some(hopped.map_err(|e| e.to_string())?);
        }
        Ok(now.map(|text| (path.to_owned(), text)))
    }

    /// Writes the accepted findings, the severities and how wires cross to the project file.
    fn save_project(&self, schematic: &Schematic) -> Result<(), String> {
        let Some((path, new)) = self.for_project(schematic)? else {
            return Ok(());
        };
        if let Some((path, text)) = self.project_with(&path, None, &new)? {
            ecad_kicad::write_project_text(&path, &text).map_err(|e| e.to_string())?;
        }
        *self.in_project.lock().unwrap_or_else(PoisonError::into_inner) = new;
        Ok(())
    }

    /// Writes the schematic to its files, and only those that change. `known` is what they were last known by, and
    /// without it whatever is there now is written over.
    pub(crate) fn save(
        &self,
        schematic: &Schematic,
        written: &BTreeSet<PathBuf>,
        known: Option<&SheetFiles>,
    ) -> SheetsSaved {
        let mut saved = SheetsSaved {
            done: Saving::Done {
                stamp: None,
                elsewhere: false,
            },
            stamps: vec![],
            written: written.clone(),
        };
        if let Err(done) = self.save_each(schematic, known, &mut saved) {
            saved.done = done;
        }
        saved
    }

    fn save_each(
        &self,
        schematic: &Schematic,
        known: Option<&SheetFiles>,
        saved: &mut SheetsSaved,
    ) -> Result<(), Saving> {
        if let Some(why) = self.refuses() {
            return Err(Saving::Failed(why.into()));
        }
        let texts = self.texts(schematic, &saved.written).map_err(Saving::Failed)?;
        // All are looked at before the first is written. One that is gone is no reason to stop.
        let is_changed = |path: &PathBuf| {
            let now = Stamp::of(path);
            known.is_some_and(|known| now.is_some() && known.stamp(path) != now)
        };
        if let Some((path, _)) = texts.iter().find(|(path, _)| is_changed(path)) {
            return Err(Saving::ChangedOnDisk(name_of(path)));
        }
        let failed = |why: String| Saving::Failed(format!("Couldn't save the project settings. {why}"));
        self.save_project(schematic).map_err(failed)?;
        let mut is_elsewhere = false;
        for (path, text) in texts {
            let failed = |e: ecad_kicad::Error| Saving::Failed(e.to_string());
            let made = Tree::parse(text).map_err(failed)?;
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|e| Saving::Failed(e.to_string()))?;
            }
            is_elsewhere |= ecad_kicad::save(&made, &path).map_err(failed)?.lock.is_some();
            saved.stamps.push((path.clone(), Stamp::of(&path)));
            saved.written.insert(path);
        }
        saved.done = Saving::Done {
            stamp: None,
            elsewhere: is_elsewhere,
        };
        Ok(())
    }
}

/// What became of a save of the schematic.
pub(crate) struct SheetsSaved {
    pub done: Saving,
    /// What the files are known by that were written, also when others failed.
    pub stamps: Vec<(PathBuf, Option<Stamp>)>,
    /// All files that are not as they were read any more.
    pub written: BTreeSet<PathBuf>,
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
