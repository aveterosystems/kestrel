//! What the footprint editor and the symbol editor share. Each opens a part of a library as a view of its own in the
//! same window, lists what it holds in the browser on the left, selects by clicks, boxes and rows in the same way,
//! and saves to its library, asking before changes are lost.
//!
//! - `opening`: putting an editor's view in front, asking for a file, and waiting for the libraries to be read
//! - `listing`: what the editor in front holds, as rows of the browser
//! - `pointer`: clicks, boxes, drags and the wheel on the drawing
//! - `selecting`: selecting by clicks, boxes and rows
//! - `boxes`: boxes figures are typed in, each under its name
//! - `saving`: asking before changes are lost, which files may be written, and what undo says

mod boxes;
mod listing;
mod opening;
mod pointer;
mod saving;
mod selecting;

pub(crate) use boxes::labelled_boxes;
pub(crate) use listing::shape_kind_name;
pub(crate) use pointer::{PartEditor, Pointing};
pub(crate) use saving::{Keeping, Then, is_kicads_own, step_note};
pub(crate) use selecting::{choose_row, row_state, select};

use gpui::{Context, Pixels, Window};

use crate::{
    footprint_editor::FootprintEditor,
    symbol_editor::SymbolEditor,
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// Whether the footprint editor or the symbol editor is in front, which then fills the drawing area.
    pub(crate) fn in_library_editor(&self) -> bool {
        self.in_footprint() || self.in_symbol()
    }

    /// Follows a drag on the drawing of the editor in front. False when neither editor is.
    pub(crate) fn library_dragged(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) -> bool {
        match (self.in_footprint(), self.in_symbol()) {
            (true, _) => self.part_dragged::<FootprintEditor>(at, cx),
            (_, true) => self.part_dragged::<SymbolEditor>(at, cx),
            _ => return false,
        }
        true
    }

    /// Ends a press on the drawing of the editor in front, or gives it back when neither editor is.
    pub(crate) fn library_released(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) -> Option<Drag> {
        match (self.in_footprint(), self.in_symbol()) {
            (true, _) => self.part_released::<FootprintEditor>(drag, window, cx),
            (_, true) => self.part_released::<SymbolEditor>(drag, window, cx),
            _ => return Some(drag),
        }
        None
    }

    /// Puts back what was being dragged in the editor in front.
    pub(crate) fn library_drag_cancelled(&mut self, cx: &mut Context<Self>) {
        match self.in_footprint() {
            true => self.part_drag_cancelled::<FootprintEditor>(cx),
            false => self.part_drag_cancelled::<SymbolEditor>(cx),
        }
    }
}
