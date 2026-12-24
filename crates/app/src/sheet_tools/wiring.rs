//! Drawing wires and buses, and marking pins that are left open.

use ecad_edit::schematic::New;
use ecad_model::{Point, WireKind};
use ecad_nets::Item;
use gpui::Context;

use crate::{
    design::names::{is_named, net_short},
    sheet_tools::{Line, SheetTools},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Starts a line, puts a corner in it, or finishes it on something it joins.
    pub(super) fn line_pressed(&mut self, at: Point, twice: bool, cx: &mut Context<Self>) {
        let landing = self.click_lands(at, cx);
        let Some(line) = &mut self.sheet_tools.line else {
            // The second click of a double-click belongs to the line that the first one finished.
            if !twice {
                self.start_line(landing.at, landing.joins, cx);
            }
            return;
        };
        if twice || landing.at == line.last() {
            if line.so_far().is_some() {
                self.finish_line(None, cx);
            }
            return;
        }
        line.add(landing.at);
        if landing.joins.is_some() {
            self.finish_line(landing.joins, cx);
        }
    }

    fn start_line(&mut self, at: Point, on: Option<Item>, cx: &mut Context<Self>) {
        let kind = if self.tool == "bus" {
            WireKind::Bus
        } else {
            WireKind::Wire
        };
        self.selection = Selection::Nothing;
        self.light_sheet(None, cx);
        self.sheet_tools = SheetTools {
            line: Some(Line::new(kind, at)),
            began_on: on.and_then(|item| self.net_named(item)),
            ..SheetTools::default()
        };
        if on.is_none() && kind == WireKind::Wire {
            self.flash("Started in open space. Click a pin or wire to finish, Esc to stop.", cx);
        }
    }

    /// Draws what has been clicked, and says what it joined at its end.
    pub(super) fn finish_line(&mut self, on: Option<Item>, cx: &mut Context<Self>) {
        let SheetTools { line, began_on, .. } = std::mem::take(&mut self.sheet_tools);
        let Some((kind, path)) = line.and_then(|line| Some((line.kind, line.so_far()?))) else {
            return cx.notify();
        };
        let note = self.joined_note(kind, began_on, on);
        if self.draft(&self.adding(New::Wire { kind, path }), cx).is_some() {
            self.flash(note, cx);
        }
    }

    fn joined_note(&self, kind: WireKind, from: Option<String>, to: Option<Item>) -> String {
        let named = to.and_then(|item| self.net_named(item));
        match (from, named) {
            (Some(a), Some(b)) if a != b => {
                let board = "The board keeps its own nets until you update it.";
                let board = if self.design.has_board { board } else { "" };
                format!("This joins {a} and {b}. {board}").trim_end().to_owned()
            }
            (_, Some(name)) => format!("Joined to {name}."),
            _ => match to.filter(|item| matches!(item, Item::Pin(..))) {
                Some(pin) => {
                    let pin = self.describe_on_sheet(pin).map_or(String::new(), |pin| pin.name);
                    format!("Joined to {pin}.")
                }
                None if kind == WireKind::Bus => "Bus placed.".into(),
                None => "Wire placed.".into(),
            },
        }
    }

    /// The name that somebody gave the net of something on the sheet, if it has one and that is known.
    fn net_named(&self, item: Item) -> Option<String> {
        if self.drafting.is_behind() {
            return None;
        }
        let nets = &self.design.nets;
        let name = nets.name(nets.net(self.sheet, item)?);
        is_named(name).then(|| net_short(name))
    }

    /// Finishes the line where the pointer is.
    pub(super) fn enter_line(&mut self, cx: &mut Context<Self>) -> bool {
        let landing = self.pointer_on_sheet().map(|at| self.click_lands(at, cx));
        let Some(line) = &mut self.sheet_tools.line else {
            return false;
        };
        if let Some(landing) = landing.filter(|l| l.at != line.last()) {
            line.add(landing.at);
        }
        self.finish_line(landing.and_then(|l| l.joins), cx);
        true
    }

    /// Puts the corner before the pointer on the other side.
    pub(super) fn turn_line(&mut self, cx: &mut Context<Self>) -> bool {
        let at = self.pointer_on_sheet().map(|at| self.click_lands(at, cx).at);
        let Some(line) = &mut self.sheet_tools.line else {
            return false;
        };
        if let Some(at) = at {
            line.turn(at);
        }
        cx.notify();
        true
    }

    /// Takes back the last corner, and with no corner left what was begun.
    pub(super) fn take_back(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(line) = &mut self.sheet_tools.line else {
            return self.end_drawing(false, cx);
        };
        if !line.take_back() {
            self.sheet_tools.line = None;
        }
        cx.notify();
        true
    }

    /// Marks a pin that is left open on purpose.
    pub(super) fn left_open(&mut self, at: Point, cx: &mut Context<Self>) {
        let landing = self.click_lands(at, cx);
        let Some(pin @ (Item::Pin(..) | Item::SheetPin(..))) = landing.joins else {
            return self.flash("Click the end of a pin that is left open on purpose.", cx);
        };
        let sheet = &self.design.schematic.sheets[self.design.schematic.instances[self.sheet].sheet];
        if sheet.no_connects.contains(&landing.at) {
            return self.flash("That pin is marked already.", cx);
        }
        if sheet.wires.iter().any(|w| [w.start, w.end].contains(&landing.at)) {
            return self.flash("There is a wire on that pin.", cx);
        }
        let name = self.describe_on_sheet(pin).map_or(String::new(), |pin| pin.name);
        if self.draft(&self.adding(New::NoConnect(landing.at)), cx).is_some() {
            self.flash(format!("{name} is left open on purpose."), cx);
        }
    }
}
