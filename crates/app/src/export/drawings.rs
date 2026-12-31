//! PDF drawings of the schematic and the board, for the Export window and for printing. What to draw is taken from the
//! design and the choices at once, and drawn in the background.

use std::sync::Arc;

use ecad_fab::{File, Options, Progress};
use ecad_model::{Board, LayerId, Schematic};
use ecad_nets::Nets;
use ecad_pdf::{About, BoardLook, SheetLook};
use ecad_render::{SheetStyle, Theme};

use super::Choices;
use crate::{NAME, workspace::Workspace};

/// Everything the PDFs need, as it was when they were asked for.
pub(crate) struct Drawings {
    schematic: Option<(Arc<Schematic>, Arc<Nets>, SheetLook)>,
    board: Option<(Board, BoardLook)>,
    about: About,
    /// What the files are called, before their endings.
    name: String,
}

impl Drawings {
    /// How many steps of progress they take.
    pub(crate) fn steps(&self) -> usize {
        let sheets = self.schematic.as_ref().map_or(0, |(s, ..)| s.instances.len());
        let pages = self.board.as_ref().map_or(0, |(board, look)| look.pages(board).len());
        sheets + pages
    }

    /// The PDFs as files. `None` when it was stopped, and the error in words for the user.
    pub(crate) fn make(&self, progress: &Progress) -> Option<Result<Vec<File>, String>> {
        let mut files = vec![];
        if let Some((schematic, nets, look)) = &self.schematic {
            match ecad_pdf::schematic(schematic, nets, look, &self.about, progress)? {
                Ok(pdf) => files.push(file(format!("{}-schematic.pdf", self.name), "Schematic", pdf)),
                Err(why) => return Some(Err(why)),
            }
        }
        if let Some((board, look)) = &self.board {
            match ecad_pdf::board(board, look, &self.about, progress)? {
                Ok(pdf) => files.push(file(format!("{}-board.pdf", self.name), "Board drawing", pdf)),
                Err(why) => return Some(Err(why)),
            }
        }
        Some(Ok(files))
    }
}

impl Workspace {
    /// What to draw of the design that is open. `options` are those of the Gerber files, whose layers are drawn.
    pub(crate) fn drawings(&self, schematic: bool, board: bool, options: &Options) -> Drawings {
        let design = &self.design;
        let choices = &self.settings.export;
        let has_sheets = !design.schematic.instances.is_empty();
        let sheets = (schematic && has_sheets).then(|| {
            let look = SheetLook {
                style: SheetStyle {
                    // The colours of a plot mean nothing on paper without the plot.
                    plotted: Arc::default(),
                    ..design.sheet_style.clone()
                },
                theme: choices.pdf_in_colour.then(|| self.sheet_theme()),
            };
            (design.schematic.clone(), design.nets.clone(), look)
        });
        let board =
            (board && design.has_board).then(|| (design.fitted(&design.board), board_look(design, choices, options)));
        Drawings {
            schematic: sheets,
            board,
            about: About {
                title: design.name.clone(),
                creator: NAME.to_owned(),
            },
            name: ecad_fab::safe_name(&options.name),
        }
    }
}

fn board_look(design: &crate::design::Design, choices: &Choices, options: &Options) -> BoardLook {
    let board = &design.board;
    let layers = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8));
    let file = design.file.as_ref().and_then(|f| f.path.file_name());
    BoardLook {
        layers: layers.filter(|&l| options.layers.contains(l)).collect(),
        together: choices.pdf_together,
        fit: choices.pdf_fit,
        frame: choices.pdf_frame,
        piece: None,
        // Paper is white, so the colours are those of a light board whatever the window shows.
        colours: choices.pdf_in_colour.then(|| Theme::light(board).layers),
        options: options.clone(),
        file: file.map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn file(name: String, about: &str, contents: Vec<u8>) -> File {
    File {
        name,
        about: about.to_owned(),
        contents,
    }
}
