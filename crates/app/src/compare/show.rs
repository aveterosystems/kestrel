//! Going to one difference: it comes into view on the board or its sheet, and is selected where it still is.

use ecad_check::erc::Spot;
use ecad_compare::Place;
use ecad_edit::body;
use ecad_model::{Point, Rect};
use gpui::Context;

use super::Comparing;
use crate::{
    drawings::{board, schematic},
    workspace::{Selection, View, Workspace},
};

impl Comparing {
    /// Where a symbol of the earlier schematic was, by the use of its sheet and its place in that sheet.
    pub(crate) fn earlier_symbol_at(&self, spot: Spot) -> Option<Point> {
        let schematic = self.earlier.schematic.as_ref()?;
        let sheet = schematic.instances.get(spot.0 as usize)?.sheet;
        let ecad_nets::Item::Symbol(i) = spot.1 else {
            return None;
        };
        Some(schematic.sheets.get(sheet)?.symbols.get(i as usize)?.place.at)
    }
}

impl Workspace {
    /// Looks at one difference of the list.
    pub(crate) fn choose_difference(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(comparing) = &mut self.compare.comparing else {
            return;
        };
        comparing.chosen = Some(at);
        let Some(difference) = comparing.differences.get(at).cloned() else {
            return;
        };
        match difference.place {
            Place::Board { before, now } => self.see_board_difference(before, now, cx),
            Place::Sheet { before, now } => self.see_sheet_difference(&before, &now, cx),
            Place::Net(name) => self.see_net(&name, cx),
        }
        cx.notify();
    }

    fn see_board_difference(
        &mut self,
        before: Option<ecad_edit::Item>,
        now: Option<ecad_edit::Item>,
        cx: &mut Context<Self>,
    ) {
        self.go_to_view(true, cx);
        let design = self.design.clone();
        let area = match (now, before) {
            (Some(item), _) => body(&design.board, item),
            (None, Some(item)) => {
                let earlier = self.compare.comparing.as_ref().and_then(Comparing::before_board);
                earlier.map_or(Rect::EMPTY, |board| body(board, item))
            }
            (None, None) => Rect::EMPTY,
        };
        self.select(now.map_or(Selection::Nothing, |item| Selection::of([item])), false, cx);
        self.look_on_board(area, cx);
    }

    fn see_sheet_difference(&mut self, before: &[Spot], now: &[Spot], cx: &mut Context<Self>) {
        self.go_to_view(false, cx);
        let spots = if now.is_empty() { before } else { now };
        let Some(&(first, _)) = spots.first() else { return };
        if !spots.iter().any(|spot| spot.0 as usize == self.sheet) {
            self.set_sheet(first as usize, cx);
        }
        let here: Vec<Spot> = spots
            .iter()
            .filter(|spot| spot.0 as usize == self.sheet)
            .copied()
            .collect();
        let area = match now.is_empty() {
            false => {
                let scene = self.design.sheets.get(self.sheet).and_then(Option::as_ref);
                scene.map_or(Rect::EMPTY, |s| {
                    here.iter().fold(Rect::EMPTY, |r, spot| r.union(s.item_bounds(spot.1)))
                })
            }
            true => {
                let comparing = self.compare.comparing.as_ref();
                let places = here.iter().filter_map(|spot| comparing?.earlier_symbol_at(*spot));
                Rect::around(places).grown(ecad_model::mm(5.))
            }
        };
        let selected = if now.is_empty() {
            Selection::Nothing
        } else {
            Selection::Drawn(here)
        };
        self.select(selected, false, cx);
        self.update_sheet(cx, |sheet| sheet.eye.look_into(area, schematic::CLOSE));
    }

    /// A net comes into view on the board where it has pads, else on the sheet where it has pins.
    fn see_net(&mut self, name: &str, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let net = design
            .board
            .nets
            .iter()
            .position(|n| &*n.name == name)
            .filter(|_| design.has_board);
        if let Some(net) = net {
            self.go_to_view(true, cx);
            let pads = design.board.footprints.iter().flat_map(|f| {
                let on = f.pads.iter().filter(|p| p.net.0 as usize == net);
                on.map(|p| f.place.apply(p.at))
            });
            let area = Rect::around(pads).grown(ecad_model::mm(1.));
            self.select(Selection::Net(ecad_model::NetId(net as u32)), false, cx);
            return self.look_on_board(area, cx);
        }
        let Some(net) = design.nets.named(name) else { return };
        self.see_sheet_difference(&[], design.nets.items(net), cx);
    }

    /// The board, or the schematic, comes into view as the difference needs.
    fn go_to_view(&mut self, on_board: bool, cx: &mut Context<Self>) {
        match self.view {
            View::Split => self.settings.layout.twin = false,
            View::Board | View::Simulate if !on_board => self.set_view(View::Schematic, cx),
            View::Simulate => self.set_view(View::Board, cx),
            View::Schematic if on_board => self.set_view(View::Board, cx),
            _ => {}
        }
    }

    fn look_on_board(&mut self, area: Rect, cx: &mut Context<Self>) {
        if area.is_empty() {
            return;
        }
        // A via or a short track is seen with what it joins around it.
        let area = area.grown(ecad_model::mm(3.));
        self.update_board(cx, |board| board.eye.look_into(area, board::CLOSE));
    }
}
