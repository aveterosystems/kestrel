//! Selecting things, by a click, by name or by likeness.

use std::time::Instant;

use gpui::{Context, Point, ScrollStrategy};

use crate::{
    drawings::On,
    workspace::{Workspace, selection::Pick},
};

impl Workspace {
    /// Selects something. `here` is set when it was clicked in a list, which then keeps its place.
    pub fn select(&mut self, pick: Pick, here: bool, cx: &mut Context<Self>) {
        let from = self.clicked.take();
        self.mark = from.or(self.mark);
        if pick == self.pick {
            return;
        }
        let d = self.design.clone();
        self.pick = pick;
        self.picked_at = Instant::now();
        self.all_pins = false;
        self.scroll("props").set_offset(Point::default());
        let on: Vec<usize> = match (&self.pick, self.picked_net()) {
            (Pick::Parts(p), _) => d
                .board
                .footprints
                .get(p[0])
                .and_then(|f| d.facts.symbols.get(f.reference()))
                .map_or(vec![], |l| l.iter().map(|s| s.0).collect()),
            (_, Some(n)) => d.facts.sheets_of.get(&n).cloned().unwrap_or_default(),
            _ => vec![],
        };
        if let Some(first) = on.first()
            && !on.contains(&self.sheet)
        {
            self.set_sheet(*first, cx);
        }
        if !here && let Some(row) = self.list_row() {
            self.list_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        let place = |on| from.filter(|f| f.0 == on).map(|f| f.1);
        self.show_on_board(place(On::Board), cx);
        self.show_on_sheet(place(On::Sheet), cx);
        cx.notify();
    }

    pub fn select_named(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let Some(name) = name else { return };
        let f = &self.design.facts;
        let part = |i: &&usize| self.design.board.footprints[**i].reference() == name;
        let pick = match f.part_list.iter().find(part) {
            Some(i) => Some(Pick::Parts(vec![*i])),
            None => f
                .net_list
                .iter()
                .find(|n| self.design.net_name(**n) == name)
                .map(|n| Pick::Net(*n)),
        };
        match pick {
            Some(p) => self.select(p, false, cx),
            None => self.flash(format!("There is no net or part called {name}."), cx),
        }
    }

    /// Adds a part to the selection, or takes it out.
    pub fn toggle_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut parts = self.picked_parts().to_vec();
        match parts.iter().position(|p| *p == i) {
            Some(k) => {
                parts.remove(k);
            }
            None => parts.push(i),
        }
        let pick = if parts.is_empty() {
            Pick::Nothing
        } else {
            Pick::Parts(parts)
        };
        self.select(pick, true, cx);
    }

    pub(crate) fn select_similar(&mut self, cx: &mut Context<Self>) {
        let b = &self.design.board;
        let alike =
            |n: usize, same: &mut dyn FnMut(usize) -> bool| -> Vec<usize> { (0..n).filter(|i| same(*i)).collect() };
        let (pick, what) = match &self.pick {
            Pick::Parts(p) => {
                let me = &b.footprints[p[0]];
                let list = alike(b.footprints.len(), &mut |i| {
                    b.footprints[i].value() == me.value() && b.footprints[i].library == me.library
                });
                (Pick::Parts(list), "same value and footprint")
            }
            Pick::Tracks(t) => {
                let me = b.tracks[t[0]];
                let list = alike(b.tracks.len(), &mut |i| {
                    b.tracks[i].width == me.width && b.tracks[i].layer == me.layer
                });
                (Pick::Tracks(list), "same width and layer")
            }
            Pick::Vias(v) => {
                let me = b.vias[v[0]];
                (
                    Pick::Vias(alike(b.vias.len(), &mut |i| b.vias[i].size == me.size)),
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
