//! The design that is open: the board and the schematic together, and what has been worked out from them once.
//!
//! - `open`: reading a design from its files
//! - `board_file`: the file the board is from, and saving it there
//! - `project_file`: the project's own file, for what KiCad's have no place for
//! - `rules_file`: KiCad's file with the project's own rules, and saving it
//! - `relayered`: the design with other copper layers
//! - `drafted`: the design after an edit of its schematic
//! - `facts`: what the panels and tables show, worked out when a design is opened
//! - `demands`: what the project asks of the design, for the checks
//! - `connections`: what is joined on the board and what is still to route, worked out after it is opened
//! - `join`: the nets of the schematic on the board, and a board made up for a schematic that has none
//! - `setup_file`: the simulation setup beside the project, and saving it there
//! - `schematic_file`: the files the schematic is from, and saving it there
//! - `sheet_files`: the files of the schematic, and reading them again when they have changed
//! - `electrical`: how much current copper carries, its resistance and its impedance
//! - `names`: how nets, footprints and lengths are written, and the order of names

pub(crate) mod board_file;
pub(crate) mod connections;
pub(crate) mod demands;
pub(crate) mod drafted;
pub(crate) mod electrical;
pub(crate) mod facts;
pub(crate) mod join;
pub(crate) mod names;
pub(crate) mod open;
pub(crate) mod project_file;
pub(crate) mod relayered;
pub(crate) mod rules_file;
pub(crate) mod schematic_file;
pub(crate) mod setup_file;
pub(crate) mod sheet_files;
#[cfg(test)]
mod tests;

use std::{path::PathBuf, sync::Arc};

use ecad_edit::{Change, schematic};
use ecad_model::{Board, CheckSettings, Footprint, LayerId, NetId, PartVariant, Schematic};
use ecad_nets::Nets;
use ecad_parts::MadeParts;
use ecad_render::{Scene, SheetScene, SheetStyle, three::Library};
use ecad_sim::Setup;
use rayon::prelude::*;

use crate::design::{
    board_file::BoardFile,
    demands::Demands,
    facts::{Facts, NetFacts},
    join::{joined, with_nets},
    names::{net_marked, net_short},
    schematic_file::SchematicFile,
    sheet_files::SheetFiles,
};
use crate::drawings::net_colours;

/// The design that is open. A clone of it costs next to nothing, so an edit makes a new one.
#[derive(Clone)]
pub(crate) struct Design {
    pub name: String,
    /// The board, with the nets that are only on the schematic so far. Without a board file it holds the schematic's
    /// parts as well, so that lists, tables and selection work the same for both.
    pub board: Board,
    /// There is a board to look at.
    pub has_board: bool,
    /// Where the board is kept, also when nothing is on it yet. The example has no file.
    pub file: Option<Arc<BoardFile>>,
    pub schematic: Arc<Schematic>,
    /// Where the schematic is kept. The example has no files.
    pub schematic_file: Option<Arc<SchematicFile>>,
    /// What those files are known by.
    pub sheet_files: Arc<SheetFiles>,
    /// The nets of the schematic. Those of the board go by the same names.
    pub nets: Arc<Nets>,
    /// After an edit these lag behind the board until they have been worked out again, but keep to its numbers.
    pub facts: Arc<Facts>,
    /// The board ready to draw. After an edit it is the board from before, until there is a new one.
    pub scene: Arc<Scene>,
    /// Every use of a sheet ready to draw.
    pub sheets: Vec<Option<Arc<SheetScene>>>,
    /// What the texts of the sheets are drawn with, as the user wants it.
    pub sheet_style: SheetStyle,
    /// What the user said about power and heat, and where that is kept. Without a place it is not kept.
    pub setup: Setup,
    pub setup_file: Option<PathBuf>,
    /// Where the board's 3D models are.
    pub library: Library,
    pub demands: Arc<Demands>,
    /// Symbols and footprints that are in no file yet, while those that the assistant proposes are on show.
    pub made: MadeParts,
    /// Something to tell the user once it is open, such as that a file was damaged.
    pub note: Option<String>,
}

fn draw_sheets(schematic: &Schematic, nets: &Arc<Nets>, sheet_style: &SheetStyle) -> Vec<Option<Arc<SheetScene>>> {
    let one = |i| SheetScene::styled(schematic, i, nets, sheet_style.clone()).map(Arc::new);
    (0..schematic.instances.len()).into_par_iter().map(one).collect()
}

impl Design {
    pub(crate) fn new(board: Board, schematic: impl Into<Arc<Schematic>>) -> Self {
        Self::styled(board, schematic, SheetStyle::default())
    }

    /// Parts that are in no file yet, with their 3D models, in place of those it had.
    pub(crate) fn use_made(&mut self, made: MadeParts) {
        self.library.made = made.models();
        self.made = made;
    }

    /// What there is before a project is opened.
    pub(crate) fn nothing() -> Self {
        Self {
            name: "No project open".to_owned(),
            ..Self::new(Board::default(), Schematic::default())
        }
    }

    /// The same with its sheets drawn in a style.
    pub(crate) fn styled(board: Board, schematic: impl Into<Arc<Schematic>>, mut sheet_style: SheetStyle) -> Self {
        if let Some(colours) = &mut sheet_style.net_colours {
            *colours = net_colours::of_sheets(&board.net_settings);
        }
        // What an edit leaves alone is known by being the very same, so it starts from what the history has.
        let schematic = schematic::History::new((*schematic.into()).clone()).schematic().clone();
        let schematic = Arc::new(schematic);
        let name = if board.title.title.is_empty() {
            "Untitled"
        } else {
            &board.title.title
        };
        let name = name.to_owned();
        let has_board = board.is_drawn();
        let nets = Arc::new(Nets::build(&schematic));
        let board = joined(board, &schematic, &nets);
        let (scene, sheets) = rayon::join(
            || Arc::new(Scene::build(&board)),
            || draw_sheets(&schematic, &nets, &sheet_style),
        );
        Self {
            name,
            facts: Arc::new(Facts::new(&board, &schematic, &nets)),
            scene,
            sheets,
            sheet_style,
            board,
            has_board,
            file: None,
            schematic,
            schematic_file: None,
            sheet_files: Arc::default(),
            nets,
            setup: Setup::default(),
            setup_file: None,
            library: Library::default(),
            demands: Arc::default(),
            made: MadeParts::default(),
            note: None,
        }
    }

    /// Takes over what the user has said about power and heat. The loads among it belong to the board.
    pub(crate) fn set_up(&mut self, setup: Setup) {
        self.board.loads = setup.loads().text().map(Into::into);
        self.setup = setup;
    }

    /// Which findings on its board are accepted, and how bad each kind is.
    pub(crate) fn check_settings(&self) -> Arc<CheckSettings> {
        let read = || self.demands.board.as_ref().map(|settings| settings.checks.clone());
        let own = self.board.check_settings.clone();
        own.unwrap_or_else(|| Arc::new(read().unwrap_or_default()))
    }

    /// The design variant it is shown and made as. `None` for the design as it is drawn.
    pub(crate) fn variant(&self) -> Option<&str> {
        self.sheet_style.variant.as_deref()
    }

    /// A board of this design as its variant builds it, for drawing it and for the files a maker gets.
    pub(crate) fn fitted(&self, board: &Board) -> Board {
        self.variant()
            .map_or_else(|| board.clone(), |variant| board.fitted(variant))
    }

    /// How a part of the board differs in the variant chosen, if it does.
    pub(crate) fn variant_of(&self, part: &Footprint) -> Option<&PartVariant> {
        let all = self.board.variants.parts.get(&part.uuid)?;
        ecad_model::variant_of(all, self.variant()?)
    }

    /// Every use of a sheet, drawn as a whole.
    pub(crate) fn draw_sheets(&self) -> Vec<Option<Arc<SheetScene>>> {
        draw_sheets(&self.schematic, &self.nets, &self.sheet_style)
    }

    /// Whether all sheets are drawn in the style they should have.
    pub(crate) fn is_in_style(&self) -> bool {
        self.sheets
            .iter()
            .flatten()
            .all(|sheet| sheet.style == self.sheet_style)
    }

    /// The design with the empty board of its file, for a schematic whose board is still to be made. `None` when there
    /// is no file, or a board to look at already.
    pub(crate) fn begun(&self) -> Option<Self> {
        let file = self.file.as_ref().filter(|_| !self.has_board)?;
        let board = with_nets(file.board().clone(), &self.schematic, &self.nets);
        Some(Self {
            facts: Arc::new(Facts::new(&board, &self.schematic, &self.nets)),
            scene: Arc::new(Scene::build(&self.fitted(&board))),
            board,
            has_board: true,
            ..self.clone()
        })
    }

    /// The design with its board after an edit. What else is known of it still has to catch up.
    pub(crate) fn edited(&self, board: Board, change: &Change) -> Self {
        Self {
            board,
            facts: self.facts.follow(change),
            ..self.clone()
        }
    }

    pub(crate) fn net_name(&self, n: NetId) -> String {
        self.board
            .nets
            .get(n.0 as usize)
            .filter(|_| n != NetId::NONE)
            .map_or_else(|| "No net".to_owned(), |net| net_short(&net.name))
    }

    /// The same with KiCad's marks, to be drawn with `widgets::marked`.
    pub(crate) fn net_marked(&self, n: NetId) -> String {
        let net = self.board.nets.get(n.0 as usize).filter(|_| n != NetId::NONE);
        net.map_or_else(|| "No net".to_owned(), |net| net_marked(&net.name))
    }

    pub(crate) fn class_name(&self, net: NetId) -> String {
        let class = self.board.nets.get(net.0 as usize).map_or(0, |n| n.class);
        self.board
            .classes
            .get(class as usize)
            .map_or("Default".to_owned(), |c| c.name.to_string())
    }

    pub(crate) fn net(&self, n: NetId) -> &NetFacts {
        const NONE: &NetFacts = &NetFacts {
            tracks: 0,
            vias: 0,
            width: (0, 0),
            by_layer: vec![],
            pins: vec![],
            amps: None,
        };
        self.facts.nets.get(n.0 as usize).unwrap_or(NONE)
    }

    pub(crate) fn layer_name(&self, layer: LayerId) -> &str {
        self.board.layers.get(layer.0 as usize).map_or("", |l| &l.name)
    }

    /// Where a layer sits among the copper ones.
    pub(crate) fn copper_at(&self, layer: LayerId) -> Option<usize> {
        self.facts.copper.iter().position(|c| *c == layer)
    }

    /// The first sheet a part is drawn on.
    pub(crate) fn sheet_of(&self, reference: &str) -> Option<usize> {
        self.facts.symbols.get(reference).map(|l| l[0].0)
    }

    /// The use of a sheet that a child sheet stands for.
    pub(crate) fn child(&self, at: usize, child: u32) -> Option<usize> {
        let all = &self.schematic.instances;
        let here = all.get(at)?;
        let c = self.schematic.sheets.get(here.sheet)?.children.get(child as usize)?;
        let path = format!("{}/{}", here.path, c.uuid);
        all.iter().position(|i| *i.path == *path)
    }

    pub(crate) fn sheet_name(&self, i: usize) -> &str {
        self.schematic.instances.get(i).map_or("", |s| &s.name)
    }
}
