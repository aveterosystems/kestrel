//! Building a board by hand: going through the bill of materials line by line and ticking off what has been placed.
//!
//! While that is on, the bill of materials lists the fitted parts of one side only. What is ticked off is kept in the
//! user's settings, and nothing in the project changes.
//!
//! - `lines`: the line that is worked on, and going to another
//! - `ticking`: ticking parts off
//! - `showing`: what the drawings of the board light and outline
//! - `panel`: the line in the properties panel; `rows`: the boxes in the table and how much is done

mod lines;
mod panel;
mod rows;
mod showing;
#[cfg(test)]
mod tests;
mod ticking;

use std::sync::LazyLock;

use ecad_fab::Placed;
use ecad_model::Side;
use gpui::{Context, Window};

use crate::{
    layout::Panel,
    workspace::{Selection, Workspace},
};

/// A board that is being built.
pub(crate) struct Assembly {
    /// The side that is worked on.
    pub side: Side,
    /// The first reference of the line that is worked on. It stays the same when the board changes.
    at: Option<String>,
    /// What the ticks of this board are kept under.
    key: String,
}

static NOTHING: LazyLock<Placed> = LazyLock::new(Placed::default);

impl Workspace {
    /// Begins to build the board that is open, or stops.
    pub(crate) fn build_by_hand(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.assembly.is_some() {
            return self.stop_building(cx);
        }
        if !self.design.has_board {
            return self.flash("There is no board to build.", cx);
        }
        let file = self.design.file.as_ref();
        let key = file.map_or(self.design.name.clone(), |file| {
            file.path.to_string_lossy().into_owned()
        });
        let seen = if self.sees_bottom(cx) { Side::Bottom } else { Side::Top };
        for side in [seen, other(seen)] {
            let (at, key) = (None, key.clone());
            self.assembly = Some(Assembly { side, at, key });
            self.list_parts();
            if !self.bom.list.lines.is_empty() {
                self.run("bom", window, cx);
                self.change_layout(cx, |layout| layout.show(Panel::Props, true));
                self.selection = Selection::Nothing;
                // The keys go through the lines at once, whatever was clicked to get here.
                self.focus.focus(window, cx);
                return self.begin_side(cx);
            }
        }
        self.assembly = None;
        self.flash("This board has no parts to place.", cx);
    }

    /// Goes back to the whole bill of materials. What was ticked off stays so.
    pub(crate) fn stop_building(&mut self, cx: &mut Context<Self>) {
        if self.assembly.take().is_some() {
            self.select(Selection::Nothing, false, cx);
        }
    }

    /// Goes over to the parts of one side, with the board turned to match.
    pub(crate) fn build_side(&mut self, side: Side, cx: &mut Context<Self>) {
        let Some(assembly) = self.assembly.as_mut().filter(|assembly| assembly.side != side) else {
            return;
        };
        (assembly.side, assembly.at) = (side, None);
        self.list_parts();
        self.selection = Selection::Nothing;
        self.see_board_side(side == Side::Bottom, cx);
        self.begin_side(cx);
    }

    /// What has been placed on the board that is being built.
    fn placed(&self) -> &Placed {
        let key = self.assembly.as_ref().map(|assembly| &assembly.key);
        key.and_then(|key| self.settings.placed.get(key)).unwrap_or(&NOTHING)
    }
}

fn other(side: Side) -> Side {
    if side == Side::Top { Side::Bottom } else { Side::Top }
}

fn side_name(side: Side) -> &'static str {
    if side == Side::Top { "top" } else { "bottom" }
}
