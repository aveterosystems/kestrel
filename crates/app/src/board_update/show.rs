//! Showing what a change is about, on the board and on its sheet.

use ecad_check::parity::{Change, Difference};
use ecad_model::{Rect, Side};
use ecad_nets::Item as Drawn;
use ecad_render::Item;
use gpui::Context;

use crate::{
    drawings::{board, schematic},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    /// Looks at one change of the list. Its part lights up and comes into view wherever it is.
    pub(super) fn choose_change(&mut self, at: usize, cx: &mut Context<Self>) {
        self.select(Selection::Nothing, true, cx);
        let Some(review) = &mut self.board_update.review else {
            return;
        };
        review.chosen = Some(at);
        let Some(difference) = review.proposal(at).map(|p| p.difference.clone()) else {
            return;
        };
        let on_board = self.design.has_board && difference.footprint.is_some();
        match self.view {
            View::Split => self.settings.layout.twin = false,
            View::Board | View::Simulate if !on_board => self.set_view(View::Schematic, cx),
            View::Simulate => self.set_view(View::Board, cx),
            View::Schematic if on_board && difference.symbols.is_empty() => self.set_view(View::Board, cx),
            _ => {}
        }
        self.see_on_board(&difference, cx);
        self.see_on_sheet(&difference, cx);
        cx.notify();
    }

    fn see_on_board(&mut self, difference: &Difference, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let Some(at) = difference.footprint.filter(|_| design.has_board) else {
            return;
        };
        let Some(part) = design.board.footprints.get(at) else {
            return;
        };
        self.see_board_side(part.side == Side::Bottom, cx);
        let area = Item::Footprint(at as u32).bounds(&design.board);
        self.update_board(cx, |board| board.eye.look_into(area, board::CLOSE));
        self.update_board_3d(cx, |solid| solid.eye.reveal(area));
    }

    fn see_on_sheet(&mut self, difference: &Difference, cx: &mut Context<Self>) {
        let on = |sheet: usize| difference.symbols.iter().any(|spot| spot.0 as usize == sheet);
        let Some(&(first, _)) = difference.symbols.first() else {
            return;
        };
        if !on(self.sheet) {
            self.set_sheet(first as usize, cx);
        }
        let Some(scene) = self.design.sheets.get(self.sheet).and_then(Option::as_ref) else {
            return;
        };
        let here = difference.symbols.iter().filter(|spot| spot.0 as usize == self.sheet);
        let area = here.fold(Rect::EMPTY, |area, spot| area.union(scene.item_bounds(spot.1)));
        self.update_sheet(cx, |sheet| sheet.eye.look_into(area, schematic::CLOSE));
    }

    /// The change that is looked at in the window.
    fn chosen_change(&self) -> Option<&Difference> {
        let review = self.board_update.review.as_ref().filter(|_| self.shows_update())?;
        Some(&review.proposal(review.chosen?)?.difference)
    }

    /// What it is about on the board, to light up. `None` when no change is looked at.
    pub(crate) fn changing_items(&self) -> Option<Vec<Item>> {
        let difference = self.chosen_change()?;
        let part = difference
            .footprint
            .filter(|_| self.design.has_board)
            .map(|at| at as u32);
        let item = part.map(|part| match difference.change {
            Change::MoveToNet { pad, .. } => Item::Pad(part, pad as u32),
            _ => Item::Footprint(part),
        });
        Some(item.into_iter().collect())
    }

    /// The same on the sheet that is on show.
    pub(crate) fn changing_symbols(&self) -> Option<Vec<Drawn>> {
        let symbols = self.chosen_change()?.symbols.iter();
        let here = symbols.filter(|spot| spot.0 as usize == self.sheet);
        Some(here.map(|spot| spot.1).collect())
    }
}
