//! The symbol editor: one symbol of a library by itself, in a view of its own beside the schematic and the board, as
//! the footprint editor has a footprint. Every change is a command of `ecad_edit::symbol` that can be undone, and
//! saving writes the symbol back into its library as KiCad would, leaving the rest of the library as it was.
//!
//! - `opening`: opening a symbol of the libraries or of a library file, a new one, or that of a placed symbol
//! - `picture`: the symbol on a sheet of its own, and what the pointer is over there
//! - `pointer`: the canvas, and what the shared pointer of `library_editor` needs to know of it
//! - `tools`: placing pins and drawing lines, arcs, circles, rectangles, polygons and texts
//! - `steps`: making a change, undoing it, and checking the symbol again in the background
//! - `properties`: the symbol and the selection in the properties panel; `pins`: the sections of selected pins;
//!   `figures`: the boxes figures are typed in; `choices`: the lists pins and drawings choose from; `units`: the
//!   units, body styles and other functions of pins, and the strip under the drawing
//! - `listing`: what it holds, as rows of the Design panel
//! - `commands`: the window's commands as they work here, and those that open it
//! - `saving`: writing it into its library

mod choices;
mod commands;
mod figures;
mod listing;
mod opening;
mod picture;
mod pins;
mod pointer;
mod properties;
mod saving;
mod steps;
#[cfg(test)]
mod tests;
mod tools;
mod units;

use std::{path::PathBuf, sync::Arc};

use ecad_canvas::Canvas;
use ecad_check::symbol::Finding;
use ecad_edit::symbol::{History, Item};
use ecad_model::{Nm, PinKind, PinShape, Point};
use gpui::{Entity, Task};

use crate::{drawings::schematic::SheetDraw, editing::typed::TypedBoxes, library_editor::Pointing};

pub(crate) use figures::Field;
pub(crate) use opening::Opened;
pub(crate) use pointer::SYMBOL_GRIDS;
pub(crate) use tools::SYMBOL_TOOLS;

/// The symbol that is open in the editor, if one is.
#[derive(Default)]
pub(crate) struct SymbolEditing {
    pub open: Option<Box<SymbolEditor>>,
    /// Waits for the libraries to be read, to open a symbol of theirs.
    waiting: Option<Task<()>>,
}

/// One symbol being edited.
pub(crate) struct SymbolEditor {
    /// Its library's file. `None` until a new symbol is saved.
    pub file: Option<PathBuf>,
    /// The library as it was opened or last saved. Saving writes the symbol into it, so the rest stays as it was.
    text: Arc<str>,
    /// What the symbol is called in that text, which is `None` until it is in it.
    old_name: Option<String>,
    /// The symbol it extends, whose drawing it takes and cannot change.
    pub base: Option<Arc<str>>,
    /// The names of every symbol in its library, to go to another.
    pub names: Vec<String>,
    pub history: History,
    /// The version of the history that is in the file.
    saved: u64,
    pub selection: Vec<Item>,
    pointing: Pointing<Item>,
    canvas: Entity<Canvas<SheetDraw>>,
    /// The version whose picture is on its way to the canvas, and the work that makes it.
    drawn: u64,
    drawing: Option<Task<()>>,
    /// What is wrong with the symbol, for the version it was found in.
    pub findings: Vec<Finding>,
    checked: Option<u64>,
    checking: Option<Task<()>>,
    /// The unit and the body style on show, where new things go.
    pub unit: u32,
    pub body: u32,
    /// The grid clicks and moves keep to, 50 mil unless it is changed at the foot of the window.
    pub grid: Nm,
    /// Whether hidden pins are drawn, dashed, so they can be picked.
    pub show_hidden: bool,
    /// The places clicked so far with a drawing tool.
    points: Vec<Point>,
    boxes: TypedBoxes<Field>,
    /// What the next pin is.
    pub pin: PinChoices,
    /// What the next row of pins is to be.
    rows: RowChoices,
}

/// What a new pin is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PinChoices {
    pub kind: PinKind,
    pub shape: PinShape,
    pub length: Nm,
    /// The way it runs from its end to the body: 0 is right and 90 is up.
    pub angle: f64,
}

impl Default for PinChoices {
    fn default() -> Self {
        Self {
            kind: PinKind::Input,
            shape: PinShape::Line,
            length: 2_540_000,
            angle: 0.0,
        }
    }
}

/// What the boxes that make a row of pins hold, until they are used.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowChoices {
    pub count: u32,
    pub step: Point,
    pub numbers: i64,
}

impl Default for RowChoices {
    fn default() -> Self {
        Self {
            count: 4,
            step: Point::new(0, 2_540_000),
            numbers: 1,
        }
    }
}

impl SymbolEditor {
    /// Whether there are changes that are not in its file.
    pub(crate) fn has_changes(&self) -> bool {
        self.history.version() != self.saved
    }

    /// The name of the symbol without that of its library.
    pub(crate) fn name(&self) -> String {
        let id = &self.history.symbol().id;
        id.split_once(':').map_or(&**id, |(_, name)| name).to_owned()
    }

    /// Whether its drawing is its own: one that extends another symbol has that one's.
    pub(crate) fn draws(&self) -> bool {
        self.base.is_none()
    }
}
