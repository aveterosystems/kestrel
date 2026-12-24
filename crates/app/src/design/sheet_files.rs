//! The files a schematic is from, and reading them again when another program has written them.

use std::{path::PathBuf, sync::Arc};

use ecad_check::parity::{Match, compare};
use ecad_edit::History;
use ecad_kicad::{LoadedSchematic, NetClasses};
use ecad_model::{Board, NetClass, Schematic};
use ecad_nets::Nets;
use ecad_render::{Scene, SheetScene};

use crate::design::{board_file::Stamp, demands::Demands, facts::Facts, join::missing_nets, usual_class};

/// The files of a schematic, with what each is known by.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SheetFiles(Vec<(PathBuf, Option<Stamp>)>);

impl SheetFiles {
    pub(super) fn of(schematic: &LoadedSchematic) -> Self {
        let mut paths: Vec<PathBuf> = schematic.files.iter().map(|file| file.path.clone()).collect();
        paths.sort();
        paths.dedup();
        Self(paths.into_iter().map(|path| (path, None)).collect()).now()
    }

    /// The same files as they are at this moment.
    pub(crate) fn now(&self) -> Self {
        let now = self.0.iter().map(|(path, _)| (path.clone(), Stamp::of(path)));
        Self(now.collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A schematic that was read again, with all that goes by it.
pub(crate) struct SheetsAgain {
    pub schematic: Arc<Schematic>,
    pub files: Arc<SheetFiles>,
    pub nets: Arc<Nets>,
    pub sheets: Vec<Option<Arc<SheetScene>>>,
    /// Nets that the board does not have yet, with their classes.
    pub new_nets: Vec<(Arc<str>, NetClass)>,
    /// Of the board with those nets.
    pub facts: Arc<Facts>,
    pub scene: Arc<Scene>,
    /// How many things on the board are not as the schematic has them now.
    pub differences: usize,
}

impl SheetsAgain {
    /// Reads the schematic of a design again, for its board as it is now.
    pub(crate) fn read(demands: &Demands, board: &Board, by: Match) -> Result<Self, String> {
        let loaded = read_whole(demands)?;
        let files = Arc::new(SheetFiles::of(&loaded));
        let schematic = loaded.schematic;
        let nets = Arc::new(Nets::build(&schematic));
        let mut classes = demands.board_file.as_deref().map(NetClasses::read);
        let mut class_of = |net: &str| classes.as_mut().map_or_else(usual_class, |classes| classes.of(net));
        let new_nets = missing_nets(board, &schematic, &nets, &mut class_of);
        let mut history = History::new(board.clone());
        history.add_nets(new_nets.clone());
        let board = history.board();
        let sheets = 0..schematic.instances.len();
        Ok(Self {
            sheets: sheets
                .map(|i| SheetScene::build(&schematic, i, &nets).map(Arc::new))
                .collect(),
            facts: Arc::new(Facts::new(board, &schematic, &nets)),
            scene: Arc::new(Scene::build(board)),
            differences: compare(&schematic, &nets, board, by).len(),
            files,
            schematic: Arc::new(schematic),
            nets,
            new_nets,
        })
    }
}

/// Reads the sheets of a design, but not ones that are damaged: that is most likely a file that is still being
/// written, and what is missing at its end would look as if someone had taken it out.
pub(crate) fn read_whole(demands: &Demands) -> Result<LoadedSchematic, String> {
    let top = demands.top_sheet.as_ref().ok_or("There is no schematic.")?;
    let loaded = ecad_kicad::load_schematic(top).map_err(|e| e.to_string())?;
    let damaged = loaded.files.iter().find(|file| !file.tree.repairs().is_empty());
    let name = damaged.map(|file| file.path.file_name().unwrap_or_default().to_string_lossy());
    match name {
        Some(name) => Err(format!("{name} is damaged.")),
        None => Ok(loaded),
    }
}
