//! The files a schematic is from, and reading them again when another program has written them.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use ecad_check::parity::{Difference, Match, compare};
use ecad_edit::{History, schematic};
use ecad_kicad::LoadedSchematic;
use ecad_model::{Board, NetClass, Schematic};
use ecad_nets::Nets;
use ecad_render::{Scene, SheetScene};
use rayon::prelude::*;

use crate::design::{
    Design,
    board_file::Stamp,
    demands::Demands,
    facts::Facts,
    join::{joined, missing_nets},
    schematic_file::SchematicFile,
};

/// The files of a schematic, with what each is known by.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SheetFiles(Vec<(PathBuf, Option<Stamp>)>);

impl SheetFiles {
    /// `since` is when they began to be read. One that was written after that may hold something else by now, so it is
    /// not known.
    pub(super) fn of(schematic: &LoadedSchematic, since: SystemTime) -> Self {
        let mut paths: Vec<PathBuf> = schematic.files.iter().map(|file| file.path.clone()).collect();
        paths.sort();
        paths.dedup();
        let known = |path: PathBuf| {
            let stamp = Stamp::of(&path).filter(|stamp| stamp.is_before(since));
            (path, stamp)
        };
        Self(paths.into_iter().map(known).collect())
    }

    /// What a file is known by.
    pub(crate) fn stamp(&self, path: &Path) -> Option<Stamp> {
        self.0.iter().find(|file| file.0 == path)?.1
    }

    /// The same after some of them have been written.
    pub(crate) fn with(&self, written: Vec<(PathBuf, Option<Stamp>)>) -> Self {
        let mut all = self.0.clone();
        for (path, stamp) in written {
            match all.iter_mut().find(|file| file.0 == path) {
                Some(file) => file.1 = stamp,
                None => all.push((path, stamp)),
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Self(all)
    }

    /// The same files as they are at this moment.
    pub(crate) fn now(&self) -> Self {
        let now = self.0.iter().map(|(path, _)| (path.clone(), Stamp::of(path)));
        Self(now.collect())
    }

    pub(crate) fn list(&self) -> &[(PathBuf, Option<Stamp>)] {
        &self.0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A schematic that was read again or edited, with all that goes by it.
pub(crate) struct SheetsAgain {
    pub schematic: Arc<Schematic>,
    /// Where it is from and what that is known by, if it was read again.
    pub files: Option<(Arc<SchematicFile>, Arc<SheetFiles>)>,
    pub nets: Arc<Nets>,
    pub sheets: Vec<Option<Arc<SheetScene>>>,
    /// Nets that the board does not have yet, with their classes.
    pub new_nets: Vec<(Arc<str>, NetClass)>,
    /// The parts and nets of the schematic, for a design without a board.
    pub parts: Option<Board>,
    /// Of the board with those nets.
    pub facts: Arc<Facts>,
    pub scene: Arc<Scene>,
    /// What on the board is not as the schematic has it now.
    pub differences: Vec<Difference>,
}

impl SheetsAgain {
    /// Reads the schematic of a design again, for its board as it is now.
    pub(crate) fn read(design: &Design, by: Match) -> Result<Self, String> {
        let since = SystemTime::now();
        let loaded = read_whole(&design.demands)?;
        let files = Arc::new(SheetFiles::of(&loaded, since));
        let schematic = schematic::History::new(loaded.schematic.clone()).schematic().clone();
        let file = Arc::new(SchematicFile::new(loaded, BTreeSet::new()));
        Ok(Self {
            files: Some((file, files)),
            ..Self::of(design, Arc::new(schematic), by)
        })
    }

    /// Works out what goes by a schematic. What `design` has already and stays the same is taken from there.
    pub(crate) fn of(design: &Design, schematic: Arc<Schematic>, by: Match) -> Self {
        let nets = Arc::new(Nets::build(&schematic));
        let (mut board, mut new_nets) = (design.board.clone(), vec![]);
        if design.has_board {
            new_nets = missing_nets(&board, &schematic, &nets);
            let mut history = History::new(board);
            history.add_nets(new_nets.clone());
            board = history.board().clone();
        } else {
            let bare = Board {
                net_settings: board.net_settings,
                ..Board::default()
            };
            board = joined(bare, &schematic, &nets);
        }
        let is_same = design.has_board && new_nets.is_empty();
        let sheets = (0..schematic.instances.len()).into_par_iter();
        Self {
            sheets: sheets.map(|at| scene_of(design, &schematic, at, &nets)).collect(),
            facts: Arc::new(Facts::new(&board, &schematic, &nets)),
            scene: if is_same {
                design.scene.clone()
            } else {
                Arc::new(Scene::build(&design.fitted(&board)))
            },
            differences: if design.has_board {
                compare(&schematic, &nets, &board, by)
            } else {
                vec![]
            },
            parts: (!design.has_board).then_some(board),
            files: None,
            schematic,
            nets,
            new_nets,
        }
    }
}

/// One use of a sheet. One that nobody edited is drawn as it was.
fn scene_of(design: &Design, schematic: &Schematic, at: usize, nets: &Arc<Nets>) -> Option<Arc<SheetScene>> {
    let known = design.sheets.get(at).and_then(Option::as_ref).filter(|scene| {
        let here = |s: &Schematic| Some(s.sheets.get(s.instances.get(at)?.sheet)?.clone());
        let (Some(was), Some(now)) = (here(&scene.schematic), here(schematic)) else {
            return false;
        };
        // The frame says how many sheets there are.
        let same_uses = scene.schematic.instances == schematic.instances;
        let same_style = scene.style == design.sheet_style;
        let same_hops = scene.schematic.wire_hops == schematic.wire_hops;
        same_uses
            && same_style
            && same_hops
            && scene.instance == at
            && Arc::ptr_eq(&was, &now)
            && Arc::ptr_eq(scene.whole(), scene)
    });
    known
        .and_then(|scene| scene.with_nets(schematic, nets))
        .or_else(|| SheetScene::styled(schematic, at, nets, design.sheet_style.clone()))
        .map(Arc::new)
}

/// Reads the sheets of a design, but not ones that are damaged: that is most likely a file that is still being
/// written, and what is missing at its end would look as if someone had taken it out.
pub(crate) fn read_whole(demands: &Demands) -> Result<LoadedSchematic, String> {
    let top = demands.top_sheet.as_ref().ok_or("No schematic open.")?;
    let loaded = ecad_kicad::load_schematic(top).map_err(|e| e.to_string())?;
    let damaged = loaded.files.iter().find(|file| !file.tree.repairs().is_empty());
    let name = damaged.map(|file| file.path.file_name().unwrap_or_default().to_string_lossy());
    match name {
        Some(name) => Err(format!("{name} is damaged.")),
        None => Ok(loaded),
    }
}
