//! Selecting things, by a click, by name or by likeness.

use std::{collections::HashSet, time::Instant};

use ecad_connect::ItemId;
use ecad_edit::Item;
use ecad_model::{Board, Rect};
use gpui::{Context, Point};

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
        self.leave_finding(cx);
        // The first press of Escape leaves what is selected, and the next one the rule.
        if pick == Selection::Nothing && self.selection == Selection::Nothing {
            self.leave_rule(cx);
        }
        if pick == self.selection {
            // It may be the only thing in a group that was gone into.
            return self.find_groups();
        }
        let design = self.design.clone();
        self.selection = pick;
        self.find_groups();
        self.selected_at = Instant::now();
        self.all_pins = false;
        self.shut_fields();
        self.assembly_follows();
        self.scroll("props").set_offset(Point::default());
        let on: Vec<usize> = match (&self.selection, self.selected_net()) {
            (Selection::Parts(p), _) => design
                .board
                .footprints
                .get(p[0])
                .and_then(|f| design.facts.symbols.get(f.reference()))
                .map_or(vec![], |l| l.iter().map(|s| s.0).collect()),
            (Selection::Drawn(l), _) => l.iter().map(|i| i.0 as usize).collect(),
            (_, Some(n)) => design.facts.sheets_of.get(&n).cloned().unwrap_or_default(),
            _ => vec![],
        };
        if let Some(first) = on.first()
            && !on.contains(&self.sheet)
        {
            self.set_sheet(*first, cx);
        }
        if !here {
            self.browse_selected(cx);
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
            None => self.flash(format!("No net or part called {name}."), cx),
        }
    }

    /// Adds a part to the selection, or takes it out.
    pub(crate) fn toggle_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let mut parts = self.selected_parts();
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

    /// Selects whatever on the board is on show and may be selected.
    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.sheet_active() {
            return self.select_all_on_sheet(cx);
        }
        let all = self.board_box(everywhere(), false, cx);
        if all == Selection::Nothing {
            self.flash("The selection filter is blocking everything.", cx);
        }
        self.select(all, false, cx);
    }

    /// Selects what the filter allows of the layer that is being worked on.
    pub(crate) fn select_on_layer(&mut self, cx: &mut Context<Self>) {
        self.select_all(cx);
        let Some(&layer) = self.design.facts.copper.get(self.board_shows.layer) else {
            return;
        };
        let board = &self.design.board;
        let is_there = |item: &Item| match *item {
            Item::Track(i) => board.tracks[i as usize].layer == layer,
            Item::Zone(i) => board.zones[i as usize].layers.contains(layer),
            Item::Shape(i) => board.shapes[i as usize].layer == layer,
            Item::Text(i) => board.texts[i as usize].layer == layer,
            Item::Via(_) | Item::Footprint(_) | Item::Property(..) => false,
        };
        let there = self.selection.things().into_iter().filter(is_there);
        self.select(Selection::of(there), false, cx);
    }

    /// Whether the selection leads to copper.
    pub(crate) fn has_copper(&self) -> bool {
        let is_copper = |i: &Item| matches!(i, Item::Track(_) | Item::Via(_) | Item::Zone(_));
        matches!(self.selection, Selection::Net(_)) || self.selection.things().iter().any(is_copper)
    }

    /// Selects the tracks and vias that copper joins to those selected, or all of them on the net that is selected.
    pub(crate) fn select_copper(&mut self, cx: &mut Context<Self>) {
        let board = &self.design.board;
        let (tracks, vias) = (0..board.tracks.len(), 0..board.vias.len());
        let all = tracks.map(ItemId::Track).chain(vias.map(ItemId::Via));
        let found: Vec<ItemId> = if let Selection::Net(net) = self.selection {
            let is_on = |i: &ItemId| match *i {
                ItemId::Track(n) => board.tracks[n].net == net,
                ItemId::Via(n) => board.vias[n].net == net,
                _ => false,
            };
            all.filter(is_on).collect()
        } else {
            // While it is being worked out again, it goes by the numbers of an older board.
            let Some(connections) = self.connections.as_ref().filter(|_| self.connecting.is_none()) else {
                self.flash("Still finding connections. Try again in a moment.", cx);
                return;
            };
            let pieces = self.selection.things().into_iter().flat_map(|i| copper_of(board, i));
            let mut found = HashSet::new();
            for piece in pieces {
                if !found.contains(&piece) {
                    found.extend(connections.state.cluster_of(piece));
                }
            }
            all.filter(|i| found.contains(i)).collect()
        };
        let things = found.into_iter().filter_map(|i| match i {
            ItemId::Track(n) => Some(Item::Track(n as u32)),
            ItemId::Via(n) => Some(Item::Via(n as u32)),
            _ => None,
        });
        match Selection::of(things) {
            Selection::Nothing => self.flash("It has no tracks or vias.", cx),
            copper => self.select(copper, false, cx),
        }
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
                let me = &board.vias[v[0]];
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
            format!("{n} similar: {what}.")
        } else {
            "Nothing similar found.".into()
        };
        self.flash(note, cx);
    }
}

/// A box that everything is in.
pub(crate) fn everywhere() -> Rect {
    Rect {
        min: ecad_model::Point::new(i64::MIN / 4, i64::MIN / 4),
        max: ecad_model::Point::new(i64::MAX / 4, i64::MAX / 4),
    }
}

/// What goes for a thing on the board when it comes to what is joined.
fn copper_of(board: &Board, item: Item) -> Vec<ItemId> {
    match item {
        Item::Track(n) => vec![ItemId::Track(n as usize)],
        Item::Via(n) => vec![ItemId::Via(n as usize)],
        Item::Zone(n) => {
            let zone = n as usize;
            let fills = board.zones[zone].fills.len();
            (0..fills).map(|fill| ItemId::Fill { zone, fill }).collect()
        }
        _ => vec![],
    }
}
