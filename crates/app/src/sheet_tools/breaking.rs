//! Breaking a wire or a bus: a click takes a stretch out of it. How long that is stays between runs.

use ecad_edit::schematic::{Command, SheetItem, stretch_around};
use ecad_model::{Nm, Point};
use ecad_nets::Item;
use gpui::{App, Context, Div, Stateful};

use crate::{
    drawings::schematic::GRID,
    editing::places::distance,
    overlays::{MenuLine, OverlayContent},
    widgets::{opens, tool_chooser},
    workspace::Workspace,
};

/// How long the stretch can be. `None` is the wire as far as its next corner or dot.
pub(crate) const LENGTHS: [Option<Nm>; 4] = [Some(2 * GRID), Some(4 * GRID), Some(8 * GRID), None];
pub(crate) const USUAL_GAP: Option<Nm> = LENGTHS[0];
const NEXT: &str = "Space";

/// What a click would take out of a wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gap {
    pub wire: SheetItem,
    pub from: Point,
    pub to: Point,
}

impl Workspace {
    pub(super) fn wire_gap_at(&self, at: Point, cx: &App) -> Option<Gap> {
        let sheet = self.design.schematic.instances.get(self.sheet)?.sheet;
        let wires = (0..).zip(self.design.schematic.sheets[sheet].wires.iter());
        let reach = self.pin_reach(cx);
        let near = wires.map(|(n, wire)| (distance(at, wire.start, wire.end), n, wire));
        let near = near.filter(|(far, ..)| *far <= reach);
        let (_, n, wire) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let ends = (wire.start, wire.end);
        let (from, to) = match self.settings.wire_gap {
            Some(length) => stretch_around(ends, at, length, GRID),
            None => ends,
        };
        let wire = SheetItem {
            sheet: sheet as u32,
            item: Item::Wire(n),
        };
        Some(Gap { wire, from, to })
    }

    pub(super) fn break_pressed(&mut self, at: Point, twice: bool, cx: &mut Context<Self>) {
        if twice {
            return;
        }
        let Some(Gap { wire, from, to }) = self.wire_gap_at(at, cx) else {
            return self.flash("Click a wire or bus.", cx);
        };
        self.draft(&Command::BreakWire { wire, from, to }, cx);
    }

    /// The button on the toolbar's row while wires are broken.
    pub(crate) fn wire_gap_in_short(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !self.breaks_wires() {
            return None;
        }
        let now = self.gap_name(self.settings.wire_gap);
        let button = tool_chooser("choose-wire-gap", "Length", now, NEXT.into(), &self.theme);
        Some(opens(button, cx, |this, at, window, cx| {
            let line = |length| {
                let name = this.gap_name(length);
                let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| this.set_wire_gap(length, cx));
                Some(line.on(length == this.settings.wire_gap))
            };
            let list = LENGTHS.map(line).into();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        }))
    }

    /// Steps to the next length by its key. False if that isn't what the key is for now.
    pub(crate) fn wire_gap_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        if chord != NEXT || !self.breaks_wires() {
            return false;
        }
        let now = LENGTHS.iter().position(|length| *length == self.settings.wire_gap);
        let next = LENGTHS[now.map_or(0, |now| (now + 1) % LENGTHS.len())];
        self.set_wire_gap(next, cx);
        self.flash(format!("{}.", self.gap_name(next)), cx);
        true
    }

    pub(crate) fn set_wire_gap(&mut self, length: Option<Nm>, cx: &mut Context<Self>) {
        self.settings.wire_gap = length;
        self.save_settings_soon(cx);
        cx.notify();
    }

    pub(crate) fn gap_name(&self, length: Option<Nm>) -> String {
        let unit = self.settings.unit;
        length.map_or("Whole segment".into(), |length| {
            format!("{} {}", unit.short(length as f64), unit.name())
        })
    }

    fn breaks_wires(&self) -> bool {
        self.tool == "breakwire" && self.draws_on_sheet()
    }
}
