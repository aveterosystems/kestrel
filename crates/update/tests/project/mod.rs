//! Projects to update: a schematic, its board and the libraries it is made from.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_check::parity::{Change, Difference, Match, Part, compare};
use ecad_edit::{Command, History};
use ecad_kicad::{FootprintFiles, KicadFolders, LoadedBoard, load_board, load_schematic, write_board};
use ecad_model::*;
use ecad_nets::Nets;
use ecad_update::{Proposal, plan};

pub struct Project {
    pub path: PathBuf,
    pub schematic: Schematic,
    pub nets: Nets,
    pub board: LoadedBoard,
    pub folders: KicadFolders,
    files: FootprintFiles,
}

impl Project {
    /// The project of a board, with KiCad's libraries in these folders.
    pub fn open(board: &Path, folders: KicadFolders) -> Self {
        let sheet = board.with_extension("kicad_sch");
        let schematic = load_schematic(&sheet)
            .unwrap_or_else(|e| panic!("{}: {e}", sheet.display()))
            .schematic;
        Self {
            nets: Nets::build(&schematic),
            schematic,
            board: load_board(board).unwrap_or_else(|e| panic!("{}: {e}", board.display())),
            path: board.to_owned(),
            folders,
            files: FootprintFiles::default(),
        }
    }

    pub fn differences(&self, board: &Board) -> Vec<Difference> {
        compare(&self.schematic, &self.nets, board, Match::Links)
    }

    /// Everything an update could do, with the footprints it needs.
    pub fn proposals(&mut self, board: &Board) -> (Vec<Proposal>, LibraryFootprints) {
        let differences = self.differences(board);
        let wanted: Vec<Arc<str>> = differences
            .iter()
            .filter_map(footprint)
            .map(|name| name.into())
            .collect();
        let found = self.footprints(board, &wanted);
        (Proposal::list(differences, board, &found), found)
    }

    pub fn footprints(&mut self, board: &Board, wanted: &[Arc<str>]) -> LibraryFootprints {
        self.files
            .find(&self.path, &board.layers, wanted, &self.folders, &|| false)
            .unwrap()
    }

    /// Carries out all that can be done. Gives how much that was.
    pub fn update(&mut self, history: &mut History) -> usize {
        let (all, footprints) = self.proposals(history.board());
        let accepted: Vec<_> = all
            .into_iter()
            .filter(|p| p.obstacle.is_none())
            .map(|p| p.difference)
            .collect();
        let to = plan(history.board(), &accepted, &footprints, &mut |_| NetClass {
            name: "Default".into(),
            ..Default::default()
        });
        history.apply(&Command::Update(Arc::new(to))).unwrap();
        accepted.len()
    }

    /// Writes a board over that of the project, and opens it again.
    pub fn save(&mut self, board: &Board) {
        let text = write_board(&self.board, board).unwrap_or_else(|e| panic!("{}: {e}", self.path.display()));
        std::fs::write(&self.path, text.to_bytes()).unwrap();
        self.board = load_board(&self.path).unwrap();
    }
}

fn footprint(difference: &Difference) -> Option<&str> {
    match &difference.change {
        Change::Add => difference.part.as_deref().map(|p: &Part| &*p.footprint),
        Change::Replace(name) => Some(name),
        _ => None,
    }
}
