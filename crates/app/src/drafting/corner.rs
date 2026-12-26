//! The squares on a selected wire: each is a corner or an end that can be dragged by itself.

use ecad_edit::schematic::SheetItem;
use ecad_model::Point;
use ecad_nets::Item;
use gpui::{App, Context};

use crate::workspace::Workspace;

/// How near its middle a square is taken hold of, in points, and the most of the line it is on.
const REACH: f64 = 7.;
const REACH_IN_LINE: f64 = 0.25;

impl Workspace {
    /// The square of the selected wire, or of the selected piece of one, at a place, with a piece that ends in it.
    pub(crate) fn wire_corner_at(&self, at: Point, cx: &App) -> Option<(SheetItem, Point)> {
        let chosen = self.chosen_on_sheets();
        if chosen.len() > 1 && self.selected_wire().is_none() {
            return None;
        }
        let here = self.design.schematic.instances[self.sheet].sheet;
        let wires = &self.design.schematic.sheets[here].wires;
        let reach = self.on_sheet(REACH, cx);
        let pieces = chosen.into_iter().filter(|i| i.sheet as usize == here);
        let ends = pieces.flat_map(|piece| {
            let Item::Wire(n) = piece.item else { return vec![] };
            let wire = &wires[n as usize];
            let reach = reach.min(wire.start.distance(wire.end) * REACH_IN_LINE);
            let near = |end: &Point| end.distance(at) <= reach;
            let ends = [wire.start, wire.end].into_iter().filter(near);
            ends.map(|end| (piece, end)).collect()
        });
        ends.min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
    }

    /// The whole wire is selected once its corner is somewhere else, as it may have more pieces then.
    pub(super) fn select_wire_of(&mut self, piece: SheetItem, cx: &mut Context<Self>) {
        self.selection = self.whole_on_sheet(piece.item);
        cx.notify();
    }
}
