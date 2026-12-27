//! The tools that draw on a sheet: what a click, a key and the pointer do while one of them is in hand.
//!
//! - `snap`: where a click lands, and what it joins there
//! - `line`: a wire while it is drawn; `wiring`: drawing wires and buses, and marking pins that are left open;
//!   `corners`: how they bend; `breaking`: taking a stretch out of one
//! - `naming`: the small box that asks for a name in the drawing, also for the words of a text
//! - `labels`: naming nets, and renaming them; `frames`: child sheets and their pins, and the
//!   corners of text boxes
//! - `power`: the menu of power symbols, and `usual_power`: those that are there without KiCad
//! - `marks`: what is drawn over the sheet meanwhile
//!
//! What follows the pointer until it is put down is in `drafting`.

mod breaking;
mod corners;
mod frames;
mod labels;
mod line;
mod marks;
mod naming;
mod power;
mod snap;
mod usual_power;
mod wiring;

use ecad_model::Point;
use gpui::{App, Context, Window};

use crate::{drafting::Template, drawings::schematic::GRID, sheet_shapes::TEXT_BOX, workspace::Workspace};
pub(crate) use breaking::{LENGTHS, USUAL_GAP};
pub(crate) use labels::usual_style;
use line::Line;
use naming::NameBox;
pub(crate) use naming::Naming;

/// The tools that work by clicks on a sheet.
const TOOLS: [&str; 10] = [
    "wire",
    "bus",
    "breakwire",
    "label",
    "global",
    "port",
    "nc",
    "sheet",
    "note",
    TEXT_BOX,
];

/// What the tool in hand has begun.
#[derive(Default)]
pub(crate) struct SheetTools {
    line: Option<Line>,
    /// What the line began on, if that has a name.
    began_on: Option<String>,
    /// The first corner of a new sheet or text box.
    corner: Option<Point>,
    naming: Option<NameBox>,
}

impl SheetTools {
    /// Whether a click has begun something that is not on the sheet yet.
    pub(crate) fn is_busy(&self) -> bool {
        self.line.is_some() || self.corner.is_some() || self.naming.is_some()
    }
}

impl Workspace {
    /// Whether the tool in hand draws on the sheet by clicks.
    pub(crate) fn draws_on_sheet(&self) -> bool {
        TOOLS.contains(&self.tool) && self.can_draft()
    }

    pub(crate) fn draws_line(&self) -> bool {
        self.sheet_tools.line.is_some()
    }

    /// The left button went down with a tool in hand. `twice` says that it is the second time in the same place.
    pub(crate) fn tool_pressed(&mut self, at: Point, twice: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.leave_name_box(window, cx) {
            return;
        }
        match self.tool {
            "wire" | "bus" => self.line_pressed(at, twice, cx),
            "breakwire" => self.break_pressed(at, twice, cx),
            "nc" => self.left_open(at, cx),
            "sheet" => self.frame_pressed(at, window, cx),
            TEXT_BOX => self.box_pressed(at, window, cx),
            "note" => self.ask_for_text(at, window, cx),
            _ => self.label_pressed(at, window, cx),
        }
        cx.notify();
    }

    /// Shows what a click would join.
    pub(crate) fn tool_hovered(&mut self, at: Point, cx: &App) {
        if self.tool == "breakwire" {
            let wire = self.wire_gap_at(at, cx).map(|gap| gap.wire.item);
            self.pointer.over = wire.map(crate::drawings::Thing::Sheet);
            return;
        }
        let is_open = self.sheet_tools.naming.is_some();
        let can_join = !is_open && !matches!(self.tool, "sheet" | "note" | TEXT_BOX);
        let landing = can_join.then(|| self.click_lands(at, cx));
        self.pointer.over = landing.and_then(|l| l.joins).map(crate::drawings::Thing::Sheet);
    }

    /// A key while something has been begun. True when it means something then.
    pub(crate) fn tool_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        match chord {
            "Escape" => self.end_drawing(true, cx),
            "Enter" => self.enter_line(cx),
            "Space" => self.turn_line(cx),
            "Backspace" | "Delete" => self.take_back(cx),
            _ => false,
        }
    }

    /// Ends what has been begun, and says whether there was something. A wire stays as far as it was clicked if
    /// `keep` is set.
    pub(crate) fn end_drawing(&mut self, keep: bool, cx: &mut Context<Self>) -> bool {
        let was = self.sheet_tools.is_busy();
        if keep && self.sheet_tools.line.is_some() {
            self.finish_line(None, cx);
        }
        self.sheet_tools = SheetTools::default();
        if was {
            cx.notify();
        }
        was
    }

    /// Begins with a tool that has just been taken, where it does not wait for a click.
    pub(crate) fn sheet_tool_taken(&mut self, cx: &mut Context<Self>) {
        if self.tool == "entry" && self.can_draft() {
            self.carry_fresh(Template::BusEntry(Point::new(2 * GRID, -2 * GRID)), cx);
        }
    }
}
