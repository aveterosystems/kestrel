//! Placing the parts that are selected on the schematic or the board: one after the other, in the order they were
//! selected, or side by side as a block. Parts that are laid out as others go one set after the other too.

use std::{collections::VecDeque, sync::Arc};

use ecad_edit::{Block, Command, Item, Twin, around, body, gather, movable};
use ecad_model::Point;
use gpui::{Context, Modifiers};

use crate::{
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

/// What follows the pointer next.
#[derive(Clone)]
pub(super) enum ToPlace {
    Part(u32),
    /// Parts that are laid out as a block is.
    Layout(Arc<Block>, Twin),
}

impl Workspace {
    /// Why the parts that are selected can't be placed now.
    pub(super) fn why_not_place_parts(&self, id: &str) -> Option<String> {
        if let Some(why) = self.why_locked().filter(|_| self.design.has_board) {
            return Some(why.into());
        }
        let why = match self.parts_to_place().len() {
            _ if !self.design.has_board => "No board open.",
            0 if matches!(self.selection, Selection::Drawn(_)) => "Not on the board yet. Update the board first.",
            0 => "Select parts first.",
            1 if id == "gather" => "Select at least two parts first.",
            _ => return None,
        };
        Some(why.into())
    }

    /// The parts among what is selected.
    pub(crate) fn parts_to_place(&self) -> Vec<u32> {
        let part = |item| match item {
            Item::Footprint(n) => Some(n),
            _ => None,
        };
        self.selected_on_board().into_iter().filter_map(part).collect()
    }

    /// Has each of them follow the pointer until it is placed, then the next.
    pub(super) fn place_one_by_one(&mut self, cx: &mut Context<Self>) {
        let parts = self.take_to_board(cx);
        self.place_next(parts.into_iter().map(ToPlace::Part).collect(), cx);
    }

    /// Goes on with the next part once one has landed.
    pub(super) fn has_placed_one(&mut self, cx: &mut Context<Self>) {
        let parts = std::mem::take(&mut self.editing.to_place);
        self.place_next(parts, cx);
    }

    /// Leaves the part that follows the pointer where it was, for the next one. False when there are no more.
    pub(super) fn skip_part(&mut self, cx: &mut Context<Self>) -> bool {
        let parts = std::mem::take(&mut self.editing.to_place);
        if parts.is_empty() {
            return false;
        }
        self.put_back(cx);
        self.place_next(parts, cx);
        true
    }

    pub(crate) fn has_parts_to_place(&self) -> bool {
        !self.editing.to_place.is_empty()
    }

    /// Puts them side by side and has them follow the pointer.
    pub(super) fn gather_parts(&mut self, cx: &mut Context<Self>) {
        let parts = self.take_to_board(cx);
        if parts.is_empty() {
            return;
        }
        let board = self.editing.history.board();
        let gathered = match gather(board, &parts).on(board) {
            Ok(gathered) => gathered,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        let items: Vec<Item> = parts.into_iter().map(Item::Footprint).collect();
        self.select(Selection::of(items.clone()), false, cx);
        let whole = around(items.iter().map(|&item| body(&gathered.board, item)));
        let middle = Point::new((whole.min.x + whole.max.x) / 2, (whole.min.y + whole.max.y) / 2);
        self.carry(items, vec![gathered], "Gather", Some(middle), false, cx);
        self.carry_to_pointer(cx);
    }

    /// Brings what is carried to the pointer, or into view while that is elsewhere.
    pub(crate) fn carry_to_pointer(&mut self, cx: &mut Context<Self>) {
        let middle = || self.board_canvas.read(cx).drawer().eye.middle();
        let at = self.pointer_on_board().unwrap_or_else(middle);
        self.carry_to(at, Modifiers::default(), cx);
    }

    /// The first of these follows the pointer. The others wait until it has landed.
    pub(super) fn place_next(&mut self, mut waiting: VecDeque<ToPlace>, cx: &mut Context<Self>) {
        // One with a locked part stays where it is.
        while self.editing.carried.is_none()
            && let Some(next) = waiting.pop_front()
        {
            match next {
                ToPlace::Part(part) => self.carry_one(part, cx),
                ToPlace::Layout(block, twin) => self.carry_layout(block, twin, cx),
            }
        }
        self.editing.to_place = waiting;
    }

    fn carry_one(&mut self, part: u32, cx: &mut Context<Self>) {
        let item = Item::Footprint(part);
        self.select(Selection::of([item]), false, cx);
        let at = self.editing.history.board().footprints[part as usize].place.at;
        self.carry(vec![item], vec![], "Move", Some(at), false, cx);
        self.carry_to_pointer(cx);
    }

    /// Selects things without moving the view to them.
    pub(super) fn select_in_view(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        let middle = || self.board_canvas.read(cx).drawer().eye.middle();
        let at = self.pointer_on_board().unwrap_or_else(middle);
        self.pointer.clicked = Some((DrawingId::Board, at));
        self.select(Selection::of(items), false, cx);
    }

    /// Lays the parts out by their main part, and has them follow the pointer with their new tracks.
    fn carry_layout(&mut self, block: Arc<Block>, twin: Twin, cx: &mut Context<Self>) {
        let board = self.editing.history.board();
        let parts: Vec<Item> = twin.parts.iter().copied().map(Item::Footprint).collect();
        let main = board.footprints[twin.parts[0] as usize].place.at;
        let twins = vec![twin];
        let command = Command::RepeatLayout { block, twins };
        let laid = match command.on(board) {
            Ok(laid) => laid,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        let new = laid
            .change
            .added
            .iter()
            .filter(|item| !matches!(item, Item::Footprint(_)));
        let items = parts.iter().chain(new).copied().collect();
        if laid.change.is_empty() {
            return self.say_locked(&laid.locked, false, cx);
        }
        self.select_in_view(parts, cx);
        self.carry(items, vec![laid], command.name(), Some(main), false, cx);
        self.carry_to_pointer(cx);
    }

    /// Those of the selected parts that aren't locked. The board in 2D takes the keys, wherever they were selected.
    pub(super) fn take_to_board(&mut self, cx: &mut Context<Self>) -> Vec<u32> {
        let is_free = |&part: &u32| {
            let found = movable(self.editing.history.board(), &[Item::Footprint(part)]);
            found.is_ok_and(|(free, _)| !free.is_empty())
        };
        let (free, locked): (Vec<u32>, Vec<u32>) = self.parts_to_place().into_iter().partition(is_free);
        let locked: Vec<Item> = locked.into_iter().map(Item::Footprint).collect();
        self.put_back(cx);
        self.show_flat_board(cx);
        self.on_sheet = false;
        self.say_locked(&locked, !free.is_empty(), cx);
        free
    }
}
