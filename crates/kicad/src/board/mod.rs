//! From a `.kicad_pcb` tree to the model.
//!
//! What each word means, and what is assumed when one is missing, is ported from KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`. This holds for every file here.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.
//!
//! The board as a whole:
//! - [`assembly`]: puts everything below together
//! - [`header`]: what stands once: settings, limits, title and old net classes
//! - [`layers`], [`stackup`] and [`nets`]: the tables that items refer to
//! - [`items`]: every item, read on all cores
//! - [`reader`]: sends an item to the file that reads it
//!
//! Items the model has a type for:
//! - [`tracks`], [`vias`], [`zones`], [`shapes`] and [`texts`]
//! - [`footprints`], with [`pads`], their [`looks`], [`margins`] and [`models`]
//! - [`pours`]: how a zone is filled, and how pads ask to be joined to it
//! - [`rings`]: which layers a via or pad keeps its ring on
//! - `teardrops`: what a pad or via asks of its teardrops
//!
//! Items that become the lines and texts KiCad draws for them:
//! - [`text_boxes`], [`tables`], [`dimensions`] with their [`dimension_text`], and [`targets`]

mod assembly;
mod covers;
mod dimension_text;
mod dimensions;
mod footprints;
mod header;
mod items;
mod layers;
mod looks;
mod machining;
mod margins;
mod models;
mod nets;
mod pads;
mod pours;
mod reader;
mod rings;
mod shapes;
mod stackup;
mod tables;
mod targets;
mod teardrops;
mod text_boxes;
mod texts;
mod tracks;
mod vias;
mod zones;

pub(crate) use footprints::read_footprint;
pub(crate) use pads::PAD_USES;
pub(crate) use pours::hatch_offsets;

use std::path::Path;
use std::sync::Arc;

use ecad_model::Board;

use crate::notes::Note;
use crate::project::Project;
use crate::write::read_marks;
use crate::{Error, Tree};

pub struct LoadedBoard {
    pub board: Board,
    /// The file. The `src` numbers in the model are node numbers in it.
    pub tree: Tree,
    /// What the file holds that the model does not, or not exactly.
    pub notes: Vec<Note>,
}

/// Reads a board, with net classes and limits from the project file next to it if there is one.
pub fn load_board(path: &Path) -> Result<LoadedBoard, Error> {
    load_board_copy(path, path)
}

/// Reads a board from a copy of its file, with everything else from where the file itself is.
pub fn load_board_copy(copy: &Path, path: &Path) -> Result<LoadedBoard, Error> {
    let tree = Tree::read(copy)?;
    if tree.root().head() != b"kicad_pcb" {
        return Err(Error::WrongKind {
            path: copy.to_owned(),
            wanted: "board",
        });
    }
    Ok(from_tree(tree, path))
}

/// Reads a board from its text, with everything else from where its file is.
pub(crate) fn from_tree(tree: Tree, path: &Path) -> LoadedBoard {
    let project = Project::read(&path.with_extension("kicad_pro"));
    let bad_project = project.is_err();
    let listed = project
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .map(|p| p.variants.clone());
    let (mut board, mut notes) = assembly::read_board(&tree, project.unwrap_or(None));
    read_marks(&tree, &mut board);
    if let Some(name) = path.file_name() {
        let name = name.to_string_lossy();
        Arc::make_mut(&mut board.variables).insert("FILENAME".into(), name.into());
    }
    board.variants = crate::variants::of_board(&tree, listed.unwrap_or_default());
    if bad_project {
        notes.insert(0, Note::of_project());
    }
    LoadedBoard { board, tree, notes }
}
