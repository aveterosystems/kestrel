//! Selecting things, by a click, by name or by likeness.

use std::time::Instant;

use gpui::{Context, Point, ScrollStrategy};

use crate::{
    drawings::DrawingId,
    workspace::{Workspace, selection::Selection},
};

impl Workspace {
    /// Selects something. `here` is set when it was clicked in a list, which then keeps its place.
    pub(crate) fn select(&mut self, pick: Selection, here: bool, cx: &mut Context<Self>) {
        self.put_back(cx);
        let from = self.pointer.clicked.take();
        self.pointer.last_click = from.or(self.pointer.last_click);
        if pick == self.selection {
            // It may be the only thing in a group that was gone into.
            return self.find_groups();
        }
        let design = self.design.clone();
        self.selection = pick;
        self.find_groups();
        self.selected_at = Instant::now();
        self.all_pins = false;
        self.scroll("props").set_offset(Point::default());
        let on: Vec<usize> = match (&self.selection, self.selected_net()) {
            (Selection::Parts(p), _) => design
                .board
                .footprints
                .get(p[0])
                .and_then(|f| design.facts.symbols.get(f.reference()))
                .map_or(vec![], |l| l.iter().map(|s| s.0).collect()),
            (_, Some(n)) => design.facts.sheets_of.get(&n).cloned().unwrap_or_default(),
            _ => vec![],
        };
        if let Some(first) = on.first()
            && !on.contains(&self.sheet)
        {
            self.set_sheet(*first, cx);
        }
        if !here && let Some(row) = self.selected_browse_row() {
            self.browser.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        let place = |on| from.filter(|f| f.0 == on).map(|f| f.1);
        self.show_on_board(place(DrawingId::Board), cx);
        self.show_on_sheet(place(DrawingId::Sheet), cx);
        self.net_selected_in_signals(cx);
        cx.notify();
    }

    pub(crate) fn select_named(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let Some(name) = name else { return };
        let facts = &self.design.facts;
        let part = |i: &&usize| self.design.board.footprints[**i].reference() == name;
        let pick = match facts.part_list.iter().find(part) {
            Some(i) => Some(Selection::Parts(vec![*i])),
            None => facts
                .net_list
                .iter()
                .find(|n| self.design.net_name(**n) == name)
                .map(|n| Selection::Net(*n)),
        };
        match pick {
            Some(p) => self.select(p, false, cx),
            None => self.flash(format!("There is no net or part called {name}."), cx),
        }
    }

    /// Adds a part to the selection, or takes it out.
    pub(crate) fn toggle_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut parts = self.selected_parts().to_vec();
        match parts.iter().position(|p| *p == i) {
            Some(k) => {
                parts.remove(k);
            }
            None => parts.push(i),
        }
        let pick = if parts.is_empty() {
            Selection::Nothing
        } else {
            Selection::Parts(parts)
        };
        self.select(pick, true, cx);
    }

    pub(crate) fn select_similar(&mut self, cx: &mut Context<Self>) {
        let board = &self.design.board;
        let alike =
            |n: usize, same: &mut dyn FnMut(usize) -> bool| -> Vec<usize> { (0..n).filter(|i| same(*i)).collect() };
        let (pick, what) = match &self.selection {
            Selection::Parts(p) => {
                let me = &board.footprints[p[0]];
                let list = alike(board.footprints.len(), &mut |i| {
                    board.footprints[i].value() == me.value() && board.footprints[i].library == me.library
                });
                (Selection::Parts(list), "same value and footprint")
            }
            Selection::Tracks(t) => {
                let me = board.tracks[t[0]];
                let list = alike(board.tracks.len(), &mut |i| {
                    board.tracks[i].width == me.width && board.tracks[i].layer == me.layer
                });
                (Selection::Tracks(list), "same width and layer")
            }
            Selection::Vias(v) => {
                let me = board.vias[v[0]];
                (
                    Selection::Vias(alike(board.vias.len(), &mut |i| board.vias[i].size == me.size)),
                    "same size",
                )
            }
            _ => {
                self.flash("Select a part, track or via first.", cx);
                return;
            }
        };
        let n = pick.len();
        self.select(pick, false, cx);
        let note = if n > 1 {
            format!("{n} alike: {what}.")
        } else {
            "Nothing else like it.".into()
        };
        self.flash(note, cx);
    }
}
