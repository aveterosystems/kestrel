//! Ticking parts off as they are placed.

use ecad_fab::PartsList;
use gpui::Context;

use super::{other, side_name};
use crate::workspace::Workspace;

impl Workspace {
    /// Ticks off the selected parts of the line, which are all of them unless one was picked.
    pub(crate) fn tick_selected(&mut self, cx: &mut Context<Self>) {
        self.list_parts();
        let Some(line) = self.line_at() else { return };
        let is_selected = |part: &u32| self.selected_parts().contains(&(*part as usize));
        let all = &self.bom.list.lines[line].parts;
        let parts: Vec<u32> = all.iter().copied().filter(is_selected).collect();
        if parts.is_empty() {
            // Something else is selected, so nobody sees which parts would be ticked.
            return self.go_to_line(line, cx);
        }
        self.tick_parts(&parts, cx);
    }

    /// Ticks off some parts, or takes the ticks away when all of them have one. Once the line that is worked on is
    /// done, the next one with work left follows.
    pub(super) fn tick_parts(&mut self, parts: &[u32], cx: &mut Context<Self>) {
        let Some(key) = self.assembly.as_ref().map(|assembly| assembly.key.clone()) else {
            return;
        };
        let board = &self.design.board;
        let placed = self.settings.placed.entry(key).or_default();
        let is_placed = !placed.left(board, parts).is_empty();
        for part in parts.iter().filter_map(|part| board.footprints.get(*part as usize)) {
            placed.set(board, part, is_placed);
        }
        self.save_settings_soon(cx);
        let line = self.line_at().map(|line| &self.bom.list.lines[line].parts);
        let is_of_line = line.is_some_and(|line| line.iter().any(|part| parts.contains(part)));
        let is_done = line.is_some_and(|line| self.placed().left(&self.design.board, line).is_empty());
        if is_placed && is_of_line && is_done {
            self.next_to_place(cx);
        } else {
            self.light_selected(None, cx);
        }
        cx.notify();
    }

    /// What to say when no line on show has anything left to place.
    pub(super) fn what_is_left(&self) -> String {
        let Some(assembly) = &self.assembly else {
            return String::new();
        };
        let board = &self.design.board;
        let left = |list: &PartsList| {
            let (done, all) = self.placed().count(board, list);
            all - done
        };
        let here = left(&self.bom.list);
        if here > 0 {
            return format!("Nothing is left in the lines on show. The filter hides {here} still to place.");
        }
        let side = other(assembly.side);
        let there = left(&PartsList::new(board, &self.list_choice(), Some(side)));
        let done = format!("Every part on the {} is placed.", side_name(assembly.side));
        match there {
            0 => done,
            1 => format!("{done} One is left on the {}.", side_name(side)),
            _ => format!("{done} {there} are left on the {}.", side_name(side)),
        }
    }
}
