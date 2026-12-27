//! Lines and shapes drawn on a sheet: putting them there, how they look, and their corners.
//!
//! The clicks and keys that draw them are those of the tools that draw on the board, in `outlines`.
//!
//! - `looks`: the width, style, colour and fill of a shape, of those that are selected or of the next one
//! - `section`: choosing them in the properties
//! - `grips`: dragging the corners of the drawing that is selected, and taking one away

mod grips;
mod looks;
mod section;

use ecad_edit::schematic::New;
use ecad_model::ShapeKind;
use gpui::{Context, Window};

use looks::Looks;
pub(crate) use looks::{Look, opaque};

use crate::{
    editing::typed::{About, TypedBoxes},
    workspace::Workspace,
};

/// The tool, by its id among the commands.
pub(crate) const SHEET_SHAPE: &str = "sheetshape";

#[derive(Default)]
pub(crate) struct SheetShapes {
    /// How the next one will look.
    next: Looks,
    /// The one box, for the width of lines.
    width: TypedBoxes<(), About>,
    drag: Option<grips::ShapeDrag>,
}

impl SheetShapes {
    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.width.forget(window, cx);
    }

    /// Whether a corner is being dragged.
    pub(crate) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lets go of a corner without moving it.
    pub(crate) fn end_drag(&mut self) {
        self.drag = None;
    }
}

impl Workspace {
    /// Whether the tool in hand draws lines and shapes on a sheet.
    pub(crate) fn draws_sheet_shape(&self) -> bool {
        self.tool == SHEET_SHAPE && self.can_draft()
    }

    /// Puts one drawing on the sheet as one step, and selects it.
    pub(crate) fn put_on_sheet(&mut self, kinds: Vec<ShapeKind>, cx: &mut Context<Self>) {
        let looks = self.sheet_shapes.next;
        let shapes = kinds.into_iter().map(|kind| looks.of_new(kind)).collect();
        if let Some(change) = self.draft(&self.adding(New::Drawing(shapes)), cx) {
            let drawn = self.selection_of(&change.added);
            self.select(drawn, false, cx);
        }
    }
}
