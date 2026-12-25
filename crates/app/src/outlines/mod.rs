//! Drawing on the board by clicks: copper areas, rule areas, keep-outs and the board's outline, lines and shapes on
//! any layer, texts and mounting holes, and changing the corners of what is there.
//!
//! What each becomes is up to `ecad_edit`. This follows the pointer and the keys.
//!
//! - `clicks`: corners, closing, and the one step that puts an outline on the board
//! - `placed`: lines and shapes, texts and holes, which the clicks make
//! - `keys`: Escape, Backspace, Enter and Space while one is drawn
//! - `choices`: what each tool makes, on the row beside the tools
//! - `grips`: dragging the corners of the area or drawing that is selected, and taking one away
//! - `marks`: what is drawn over the board meanwhile
//! - `properties`: the panel while a tool is in hand, and that of a rule area
//! - `lasso`: selecting by a free shape drawn round things

mod choices;
mod clicks;
mod grips;
mod keys;
mod lasso;
mod marks;
mod placed;
mod properties;

use ecad_edit::outline::Drawing;
use ecad_model::{LayerId, NetId, Point};
use gpui::Context;

pub(crate) use choices::OutlineChoices;
use grips::GripDrag;

use crate::{drawings::DrawingId, workspace::Workspace};

/// The tools that draw on the board by clicks.
const TOOLS: [&str; 7] = ["zone", "rulearea", "keepout", "outline", "shape", "text", "hole"];

/// The tools that put copper areas or rule areas on a copper layer.
const ON_COPPER: [&str; 3] = ["zone", "rulearea", "keepout"];

/// What the tool in hand has begun, and what it will make.
#[derive(Default)]
pub(crate) struct Outlines {
    drawing: Option<Drawing>,
    /// The clicks so far of what is made from a fixed number of them, such as the two corners of a box.
    points: Vec<Point>,
    /// The net of the next copper area.
    net: NetId,
    /// The layer of the next drawing or text. `None` until one is chosen.
    layer: Option<LayerId>,
    grip: Option<GripDrag>,
    /// The corners of the lasso being drawn.
    lasso: Vec<Point>,
}

impl Outlines {
    /// Whether something has been begun that is not on the board yet.
    pub(crate) fn is_busy(&self) -> bool {
        self.drawing.is_some() || !self.points.is_empty()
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
    /// Whether the tool in hand draws on the board by clicks.
    pub(crate) fn draws_outline(&self) -> bool {
        TOOLS.contains(&self.tool) && self.can_edit() && self.drawing_in_pane(1) == DrawingId::Board
    }

    /// Why a tool that draws on the board cannot be taken. `None` for every other command.
    pub(crate) fn why_not_outline(&self, id: &str) -> Option<String> {
        if !TOOLS.contains(&id) {
            return None;
        }
        if !self.design.has_board {
            return Some("There is no board to draw on.".into());
        }
        let has_copper = !self.design.facts.copper.is_empty();
        (ON_COPPER.contains(&id) && !has_copper).then(|| "The board has no copper layers.".into())
    }

    /// Gives up what has been begun, and says whether there was something.
    pub(crate) fn end_outline(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.outlines.is_busy() || self.outlines.is_dragging();
        self.outlines.drawing = None;
        self.outlines.points.clear();
        self.outlines.grip = None;
        if was {
            cx.notify();
        }
        was
    }

    /// Whether the tool in hand makes what it makes from a fixed number of clicks, such as the two corners of a box.
    pub(crate) fn draws_box(&self) -> bool {
        self.draws_outline() && self.settings.outlines.bend(self.tool).is_none()
    }

    /// What the tool row says while something is drawn, or before it is begun.
    pub(crate) fn outline_note(&self) -> Option<&'static str> {
        if !self.draws_outline() {
            return None;
        }
        let clicks = self.outlines.points.len();
        if self.draws_box() {
            return Some(self.click_note(clicks));
        }
        let open = self.tool == "shape" && self.settings.outlines.shape.clicks().is_none() && self.draws_lines();
        match (self.outlines.is_busy(), open) {
            (true, true) => Some("Click the next corner. Double-click or Enter ends the lines."),
            (true, false) => Some("Click the start to close it. Backspace takes back a corner."),
            (false, true) => Some("Click where the lines start."),
            (false, false) if self.tool == "shape" => Some("Click the corners."),
            (false, false) => None,
        }
    }

    /// Whether the drawing tool makes lines that stay open.
    pub(super) fn draws_lines(&self) -> bool {
        self.settings.outlines.shape == ecad_edit::outline::ShapeTool::Line
    }

    /// What to click next with a tool that makes what it makes from a fixed number of clicks.
    fn click_note(&self, clicks: usize) -> &'static str {
        use ecad_edit::outline::ShapeTool;
        match (self.tool, self.settings.outlines.shape, clicks) {
            ("text", ..) => "Click where the text goes.",
            ("hole", ..) => "Click where it goes.",
            ("shape", ShapeTool::Circle, 0) => "Click the centre of the circle.",
            ("shape", ShapeTool::Circle, _) => "Click a point on the circle.",
            ("shape", ShapeTool::Arc, 0) => "Click where the arc starts.",
            ("shape", ShapeTool::Arc, 1) => "Click a point the arc goes through.",
            ("shape", ShapeTool::Arc, _) => "Click where the arc ends.",
            (_, _, 0) => "Click two opposite corners.",
            _ => "Click the opposite corner.",
        }
    }

    /// The copper layer being worked on, where new areas go.
    fn active_copper(&self) -> Option<LayerId> {
        self.design.facts.copper.get(self.board_shows.layer).copied()
    }

    /// The layer new drawings and texts go on: the one chosen for them, or else the front silkscreen.
    pub(crate) fn drawing_layer(&self) -> Option<LayerId> {
        let board = &self.design.board;
        let chosen = self.outlines.layer.filter(|l| (l.0 as usize) < board.layers.len());
        chosen
            .or_else(|| board.layer("F.SilkS"))
            .or_else(|| self.active_copper())
    }
}
