//! The footprint editor: one footprint of a library by itself, in a view of its own beside the schematic and the board,
//! as Altium opens a library in a tab of its own. Every change is a command of `ecad_edit::footprint` that can be
//! undone, and saving writes the footprint's own file as KiCad would.
//!
//! - `opening`: opening a footprint's file, a new footprint, or that of a placed part, and closing it again
//! - `picture`: the footprint as a small board on the board's own canvas, and what the pointer is over there
//! - `pointer`: clicks, boxes, drags and the wheel on it
//! - `tools`: drawing pads, lines, arcs, circles, rectangles, polygons and texts
//! - `steps`: making a change, undoing it, and checking the footprint again in the background
//! - `properties`: the selection in the properties panel; `figures`: the boxes its figures are typed in; `pads`:
//!   the choices for pads and the section that makes rows of them
//! - `listing`: what it holds, as rows of the browser on the left
//! - `commands`: the window's commands as they work here, and those that open it
//! - `saving`: writing it to its file, and asking before changes are lost

mod commands;
mod figures;
mod listing;
mod opening;
mod pads;
mod picture;
mod pointer;
mod properties;
mod saving;
mod steps;
#[cfg(test)]
mod tests;
mod tools;

use std::{path::PathBuf, sync::Arc};

use ecad_canvas::Canvas;
use ecad_check::footprint::Finding;
use ecad_edit::footprint::{History, Item};
use ecad_model::{LayerId, PadKind, Point, Rect};
use gpui::{Entity, Task};

use crate::{
    drawings::board::{BoardDraw, SharedBoardOnCard},
    editing::typed::TypedBoxes,
};

pub(crate) use figures::Field;
use figures::RowChoices;
pub(crate) use tools::FOOTPRINT_TOOLS;

/// The footprint that is open in the editor, if one is.
#[derive(Default)]
pub(crate) struct FootprintEditing {
    pub open: Option<Box<FootprintEditor>>,
    /// Waits for the libraries to be read, to open a footprint of theirs.
    waiting: Option<Task<()>>,
}

/// One footprint being edited.
pub(crate) struct FootprintEditor {
    /// Its file. `None` until a new footprint is saved.
    pub file: Option<PathBuf>,
    /// The file as it was opened or last saved. Saving writes the changes into it, so what is not understood stays.
    text: Arc<str>,
    pub history: History,
    /// The version of the history that is in the file.
    saved: u64,
    pub selection: Vec<Item>,
    hovered: Option<Item>,
    canvas: Entity<Canvas<BoardDraw>>,
    on_card: SharedBoardOnCard,
    /// The version whose picture is on its way to the canvas, and the work that makes it.
    drawn: u64,
    drawing: Option<Task<()>>,
    /// What is wrong with the footprint, for the version it was found in.
    pub findings: Vec<Finding>,
    checked: Option<u64>,
    checking: Option<Task<()>>,
    /// The layer that lines, arcs and the rest are drawn on, and the kind of the next pad.
    pub layer: LayerId,
    pub pad_kind: PadKind,
    /// The places clicked so far with a drawing tool, and where the pointer is.
    points: Vec<Point>,
    pointer: Option<Point>,
    /// The start of a measurement, and its end once that is placed.
    measured: Option<(Point, Option<Point>)>,
    /// Where the left button went down with the select tool, and the box drawn from there.
    pressed_at: Option<Point>,
    boxed: Option<(Rect, bool)>,
    /// What is being dragged, moved by this much, drawn before it is a step.
    carried: Option<(Vec<Item>, Point)>,
    boxes: TypedBoxes<Field>,
    /// What the next rows of pads are to be.
    rows: RowChoices,
    /// The number the next new pad gets.
    next_number: Arc<str>,
}

impl FootprintEditor {
    /// Whether there are changes that are not in its file.
    pub(crate) fn has_changes(&self) -> bool {
        self.history.version() != self.saved
    }

    /// The name of the footprint, which is also that of its file.
    pub(crate) fn name(&self) -> String {
        footprint_name(&self.history.footprint().library).to_owned()
    }
}

/// The name of a footprint without its library.
fn footprint_name(library: &str) -> &str {
    library.rsplit(':').next().unwrap_or(library)
}
