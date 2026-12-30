//! Drawing on the board by clicks: copper areas, rule areas, keep-outs and the board's outline, lines and shapes on
//! any layer, texts, dimensions and mounting holes, and changing the corners of what is there. The lines and shapes of a
//! sheet are clicked the same way.
//!
//! What each becomes is up to `ecad_edit`, and to `sheet_shapes` on a sheet. This follows the pointer and the keys.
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
use ecad_model::{Keepout, LayerId, LayerSet, NetId, Point};
use gpui::Context;

pub(crate) use choices::{AREA_CORNERS, AreaCorners, EDGE_SHAPES, EdgeShape, HOLE_KINDS, NEXT, OutlineChoices};
use grips::GripDrag;
pub(crate) use marks::{gold, pieces};

use crate::{drawings::DrawingId, sheet_shapes::SHEET_SHAPE, workspace::Workspace};

/// The tools that draw on the board by clicks.
const TOOLS: [&str; 11] = [
    "zone",
    "rulearea",
    "keepout",
    "partroom",
    "outline",
    "shape",
    "text",
    "dim",
    "hole",
    "gridorigin",
    "drillorigin",
];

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
    /// The layers of the next copper area or rule area, for as long as this layer is the one being worked on. Without,
    /// they go on that one alone.
    area_layers: Option<(LayerId, LayerSet)>,
    /// What the next rule area keeps out. `None` for the usual.
    forbids: Option<Keepout>,
    /// The layer of the next drawing or text. `None` until one is chosen.
    layer: Option<LayerId>,
    /// The same of the next dimension, as those go on a layer that is not printed.
    dimension_layer: Option<LayerId>,
    grip: Option<GripDrag>,
    /// The corners of the lasso being drawn.
    lasso: Vec<Point>,
}

impl Outlines {
    /// Whether something has been begun that is not on the board yet.
    pub(crate) fn is_busy(&self) -> bool {
        self.drawing.is_some() || !self.points.is_empty()
    }

    /// The clicks so far of what is made from a fixed number of them.
    pub(crate) fn points(&self) -> &[Point] {
        &self.points
    }

    /// Whether a corner is being dragged.
    pub(crate) fn is_dragging(&self) -> bool {
        self.grip.is_some()
    }

    /// Whether a drag with the left button is about a corner or a lasso, and so draws no box to select with.
    pub(crate) fn takes_drag(&self) -> bool {
        self.is_dragging() || self.is_lassoing()
    }

    /// Has the next click be the second again.
    pub(crate) fn begin_at(&mut self, at: Point) {
        self.points = vec![at];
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

    /// The same for a sheet as well, whose lines and shapes are clicked like those of the board.
    pub(crate) fn draws_by_clicks(&self) -> bool {
        self.draws_outline() || self.draws_sheet_shape()
    }

    /// Whether the tool in hand draws lines and shapes, on the board or on a sheet.
    pub(super) fn draws_shape(&self) -> bool {
        matches!(self.tool, "shape" | SHEET_SHAPE)
    }

    /// Why a tool that draws on the board cannot be taken. `None` for every other command.
    pub(crate) fn why_not_outline(&self, id: &str) -> Option<String> {
        if !TOOLS.contains(&id) {
            return None;
        }
        if !self.design.has_board {
            return Some("No board open.".into());
        }
        if id == "partroom" && self.selected_parts().is_empty() {
            return Some("Select the parts first, then draw their room.".into());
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
        self.sheet_shapes.end_drag();
        if was {
            cx.notify();
        }
        was
    }

    /// Whether the tool in hand makes what it makes from a fixed number of clicks, such as the two corners of a box.
    pub(crate) fn draws_box(&self) -> bool {
        self.draws_by_clicks() && self.settings.outlines.bend(self.tool).is_none()
    }

    /// What the tool row says while something is drawn, or before it is begun.
    pub(crate) fn outline_note(&self) -> Option<&'static str> {
        if !self.draws_by_clicks() {
            return None;
        }
        let clicks = self.outlines.points.len();
        if self.draws_box() {
            return Some(self.click_note(clicks));
        }
        let open = self.draws_shape() && self.draws_lines();
        match (self.outlines.is_busy(), open) {
            (true, true) => Some("Click the next corner. Double-click or Enter to finish."),
            (true, false) => Some("Click the start to close it. Backspace undoes a corner."),
            (false, true) => Some("Click the first point."),
            (false, false) if self.draws_shape() => Some("Click the corners."),
            (false, false) => None,
        }
    }

    /// Whether the drawing tool makes lines that stay open.
    pub(super) fn draws_lines(&self) -> bool {
        self.settings.outlines.shape_of(self.tool) == ecad_edit::outline::ShapeTool::Line
    }

    /// What to click next with a tool that makes what it makes from a fixed number of clicks.
    fn click_note(&self, clicks: usize) -> &'static str {
        use ecad_edit::outline::ShapeTool;
        match (self.tool, self.settings.outlines.shape_of(self.tool), clicks) {
            ("text", ..) => "Click to place the text.",
            ("dim", ..) => self.settings.outlines.dimension.kind.note(clicks),
            ("hole", ..) => "Click where it goes.",
            ("gridorigin", ..) => "Click where the grid starts.",
            ("drillorigin", ..) => "Click where drill files are measured from.",
            ("shape" | SHEET_SHAPE, ShapeTool::Circle, 0) => "Click the centre of the circle.",
            ("shape" | SHEET_SHAPE, ShapeTool::Circle, _) => "Click a point on the circle.",
            ("shape" | SHEET_SHAPE, ShapeTool::Arc, 0) => "Click the start of the arc.",
            ("shape" | SHEET_SHAPE, ShapeTool::Arc, 1) => "Click a point on the arc.",
            ("shape" | SHEET_SHAPE, ShapeTool::Arc, _) => "Click the end of the arc.",
            (_, _, 0) => "Click two opposite corners.",
            _ => "Click the opposite corner.",
        }
    }

    /// The copper layer being worked on, where new areas go.
    fn active_copper(&self) -> Option<LayerId> {
        self.design.facts.copper.get(self.board_shows.layer).copied()
    }

    /// The layers a new area goes on. A keep-out is on every one, as in Altium.
    fn layers_for_area(&self) -> Option<LayerSet> {
        if self.tool == "keepout" {
            return Some(self.design.board.copper().collect());
        }
        let active = self.active_copper()?;
        let chosen = self.outlines.area_layers.filter(|(on, _)| *on == active);
        let copper: LayerSet = self.design.board.copper().collect();
        let chosen = chosen.map(|(_, layers)| LayerSet(layers.0 & copper.0));
        Some(chosen.unwrap_or_else(|| std::iter::once(active).collect()))
    }

    /// What a new rule area keeps out. A keep-out forbids everything, as in Altium.
    fn next_forbids(&self) -> Keepout {
        // What KiCad forbids in a new rule area, from `pcbnew/zone_settings.cpp`.
        let usual = Keepout {
            tracks: true,
            vias: true,
            pads: true,
            copper: true,
            footprints: self.tool == "keepout",
        };
        self.outlines
            .forbids
            .filter(|_| self.tool == "rulearea")
            .unwrap_or(usual)
    }

    /// The layer new drawings and texts go on: the one chosen for them, or else the front silkscreen. Dimensions go on
    /// one that is not printed, as in KiCad.
    pub(crate) fn drawing_layer(&self) -> Option<LayerId> {
        let board = &self.design.board;
        let (chosen, usual) = match self.tool {
            "dim" => (self.outlines.dimension_layer, "Dwgs.User"),
            _ => (self.outlines.layer, "F.SilkS"),
        };
        chosen
            .filter(|l| (l.0 as usize) < board.layers.len())
            .or_else(|| board.layer(usual))
            .or_else(|| self.active_copper())
    }
}
