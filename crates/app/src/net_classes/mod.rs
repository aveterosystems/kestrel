//! Which class nets are in, and the colours of nets and classes, wherever they can be changed. The project keeps both for
//! the schematic and the board. They are saved along with the board's file, which may still be empty.
//!
//! - `moving`: which classes nets are in and what puts them there, and moving them to another
//! - `section`: both in the properties of nets

mod moving;
mod section;
#[cfg(test)]
pub(crate) mod tests;

use ecad_edit::{Change, Command, NetEdit};
use ecad_model::NetId;
use gpui::Context;

use crate::workspace::{Selection, Workspace};

/// Why neither can change, if they cannot.
pub(crate) const NEEDS_BOARD: &str = "No board file. Net classes and colours are saved with it.";

impl Workspace {
    /// Changes classes or who is in them. `None` when nothing came of it.
    pub(crate) fn change_classes(&mut self, edit: NetEdit, cx: &mut Context<Self>) -> Option<Change> {
        if !self.begin_nets(cx) {
            return None;
        }
        // What is on its way with the pointer was worked out for the rules as they are.
        self.put_back(cx);
        self.edit(&Command::Nets(edit), cx)
    }

    /// Goes over to the empty board of the project's file if nothing is on it yet, as the settings of nets are changed
    /// there. What is selected stays. False without such a file, which is said.
    pub(crate) fn begin_nets(&mut self, cx: &mut Context<Self>) -> bool {
        if self.design.has_board {
            return true;
        }
        let selection = match &self.selection {
            Selection::Net(net) => Err(self.design.board.nets[net.0 as usize].name.clone()),
            Selection::Drawn(drawn) => Ok(Selection::Drawn(drawn.clone())),
            _ => Ok(Selection::Nothing),
        };
        if self.begin_board(cx).is_none() {
            self.flash(NEEDS_BOARD, cx);
            return false;
        }
        // Nets have other numbers there.
        self.selection = selection.unwrap_or_else(|name| {
            let place = self.design.board.nets.iter().position(|net| net.name == name);
            place.map_or(Selection::Nothing, |at| Selection::Net(NetId(at as u32)))
        });
        true
    }
}
