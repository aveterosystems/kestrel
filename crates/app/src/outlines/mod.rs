//! Drawing copper areas, rule areas, keep-outs and the board's outline by clicks, and changing the corners of those
//! that are there.
//!
//! What an outline is and what becomes of it is up to `ecad_edit::outline`. This follows the pointer and the keys.
//!
//! - `clicks`: corners, closing, and the one step that puts it on the board
//! - `keys`: Escape, Backspace, Enter and Space while one is drawn
//! - `choices`: how corners go and what the outline is, on the row beside the tools
//! - `grips`: dragging the corners of the area or outline that is selected, and taking one away
//! - `marks`: what is drawn over the board meanwhile
//! - `properties`: the panel while a tool is in hand, and that of a rule area

mod choices;
mod clicks;
mod grips;
mod keys;
mod marks;
mod properties;

use ecad_edit::outline::Drawing;
use ecad_model::{LayerId, NetId, Point};
use gpui::Context;

pub(crate) use choices::OutlineChoices;
use grips::GripDrag;

use crate::{drawings::DrawingId, workspace::Workspace};

/// The tools that draw outlines on the board.
const TOOLS: [&str; 4] = ["zone", "rulearea", "keepout", "outline"];

/// What the tool in hand has begun, and what it will make.
#[derive(Default)]
pub(crate) struct Outlines {
    drawing: Option<Drawing>,
    /// The first corner of a box for the board's outline.
    corner: Option<Point>,
    /// The net of the next copper area.
    net: NetId,
    grip: Option<GripDrag>,
}

impl Outlines {
    /// Whether something has been begun that is not on the board yet.
    pub(crate) fn is_busy(&self) -> bool {
        self.drawing.is_some() || self.corner.is_some()
    }

    /// Whether a corner is being dragged.
    pub(crate) fn is_dragging(&self) -> bool {
        self.grip.is_some()
    }

    /// Lets go of a corner without moving it.
    pub(crate) fn end_drag(&mut self) {
        self.grip = None;
    }
}

impl Workspace {
    /// Whether the tool in hand draws an outline on the board.
    pub(crate) fn draws_outline(&self) -> bool {
        TOOLS.contains(&self.tool) && self.can_edit() && self.drawing_in_pane(1) == DrawingId::Board
    }

    /// Why a tool that draws outlines cannot be taken. `None` for every other command.
    pub(crate) fn why_not_outline(&self, id: &str) -> Option<String> {
        if !TOOLS.contains(&id) {
            return None;
        }
        if !self.design.has_board {
            return Some("There is no board to draw on.".into());
        }
        let has_copper = !self.design.facts.copper.is_empty();
        (id != "outline" && !has_copper).then(|| "The board has no copper layers.".into())
    }

    /// Gives up what has been begun, and says whether there was something.
    pub(crate) fn end_outline(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.outlines.is_busy() || self.outlines.is_dragging();
        self.outlines.drawing = None;
        self.outlines.corner = None;
        self.outlines.grip = None;
        if was {
            cx.notify();
        }
        was
    }

    /// Whether the tool in hand draws the board's outline as a rectangle, by two corners.
    pub(crate) fn draws_box(&self) -> bool {
        self.draws_outline() && self.settings.outlines.bend(self.tool).is_none()
    }

    /// What the tool row says while an outline is drawn, or before a rectangle is begun.
    pub(crate) fn outline_note(&self) -> Option<&'static str> {
        match (self.draws_box(), self.outlines.is_busy()) {
            (true, false) => Some("Click two opposite corners."),
            (true, true) => Some("Click the opposite corner."),
            (false, true) if self.draws_outline() => {
                Some("Click the start to close it. Backspace takes back a corner.")
            }
            _ => None,
        }
    }

    /// The copper layer being worked on, where new areas go.
    fn active_copper(&self) -> Option<LayerId> {
        self.design.facts.copper.get(self.board_shows.layer).copied()
    }
}
