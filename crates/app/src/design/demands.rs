//! What the project asks of the design. It is read with the design, as the board's file holds some of it.

use std::path::{Path, PathBuf};

use ecad_kicad::{LoadedBoard, LoadedSchematic, Note, NoteKind, load_erc_settings, load_settings};
use ecad_model::{DesignSettings, ErcSettings};

/// What the checks go by. Where something could not be read, the error says what and why.
#[derive(Clone)]
pub(crate) struct Demands {
    pub board: Result<DesignSettings, String>,
    pub schematic: Result<ErcSettings, String>,
    /// The file of the board. The project's list of footprint libraries is beside it.
    pub board_file: Option<PathBuf>,
    /// The file of the top sheet. The project's list of libraries is beside it.
    pub top_sheet: Option<PathBuf>,
    /// What was not read of the files, or not as it stands there, in sentences. None of it can be checked.
    pub unread: Vec<String>,
}

/// The usual ones, for a design that has no files.
impl Default for Demands {
    fn default() -> Self {
        Self {
            board: Ok(DesignSettings::default()),
            schematic: Ok(ErcSettings::default()),
            board_file: None,
            top_sheet: None,
            unread: vec![],
        }
    }
}

impl Demands {
    /// `path` is any file of the project, and `notes` what went wrong with its files as a whole.
    pub(super) fn read(
        path: &Path,
        board: Option<&LoadedBoard>,
        schematic: Option<&LoadedSchematic>,
        notes: &[String],
    ) -> Self {
        let top_sheet = path.with_extension("kicad_sch");
        let board_file = path.with_extension("kicad_pcb");
        let settings = board.map(|board| load_settings(&board_file, board));
        Self {
            board: settings.unwrap_or(Ok(DesignSettings::default())).map_err(why),
            schematic: load_erc_settings(&top_sheet).map_err(why),
            board_file: board.is_some().then_some(board_file),
            top_sheet: schematic.is_some().then_some(top_sheet),
            unread: notes.iter().cloned().chain(left_out(board, schematic)).collect(),
        }
    }

    /// The same for a board with other copper layers, as some of it goes by the places of things in its file.
    pub(super) fn for_board(&self, path: &Path, board: &LoadedBoard) -> Self {
        Self {
            board: load_settings(path, board).map_err(why),
            ..self.clone()
        }
    }
}

fn why(error: ecad_kicad::Error) -> String {
    format!("What the project asks for could not be read. {error}")
}

/// What was wrong in the files and is not in the design.
fn left_out(board: Option<&LoadedBoard>, schematic: Option<&LoadedSchematic>) -> Vec<String> {
    let wrong = |note: &&Note| note.kind == NoteKind::Problem;
    let of_board = board.iter().flat_map(|board| &board.notes).filter(wrong);
    let of_sheets = schematic.iter().flat_map(|schematic| &schematic.notes).filter(wrong);
    let on_board = of_board.map(|note| format!("Board: {note}."));
    let on_sheets = of_sheets.map(|note| format!("Schematic: {note}."));
    on_board.chain(on_sheets).collect()
}
