//! The line that is worked on, and going to another.

use gpui::Context;

use super::side_name;
use crate::{
    layout::Panel,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The line that is worked on: that of the part that is selected, or the last one that was.
    pub(super) fn line_at(&self) -> Option<usize> {
        let assembly = self.assembly.as_ref()?;
        let lines = &self.bom.list.lines;
        if let Some(&part) = self.selected_parts().first() {
            return lines.iter().position(|line| line.parts.contains(&(part as u32)));
        }
        let at = assembly.at.as_ref()?;
        lines.iter().position(|line| line.references.contains(at))
    }

    /// Goes to the first line of a side with parts left to place, or to its first line when all is done.
    pub(super) fn begin_side(&mut self, cx: &mut Context<Self>) {
        let list = &self.bom.list;
        let order: Vec<usize> = (0..list.lines.len()).collect();
        let first = self.placed().next_line(&self.design.board, list, &order, None);
        match first.or(order.first().copied()) {
            Some(line) => self.go_to_line(line, cx),
            None => {
                self.light_selected(None, cx);
                let side = self.assembly.as_ref().map_or("", |assembly| side_name(assembly.side));
                self.flash(format!("There is nothing to place on the {side}."), cx);
            }
        }
    }

    /// Goes to the line before or after, whether it is done or not.
    pub(crate) fn step_line(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.list_parts();
        let order = self.line_order();
        let at = self.line_at().and_then(|at| order.iter().position(|line| *line == at));
        let to = match at {
            Some(at) if forward => at + 1,
            Some(0) => return,
            Some(at) => at - 1,
            None => 0,
        };
        if let Some(&line) = order.get(to) {
            self.go_to_line(line, cx);
        }
    }

    /// Goes to the next line with parts left to place, or says that there is none.
    pub(super) fn next_to_place(&mut self, cx: &mut Context<Self>) {
        let (board, list) = (&self.design.board, &self.bom.list);
        let next = self.placed().next_line(board, list, &self.line_order(), self.line_at());
        if let Some(line) = next {
            return self.go_to_line(line, cx);
        }
        self.light_selected(None, cx);
        self.flash(self.what_is_left(), cx);
    }

    pub(super) fn go_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(found) = self.bom.list.lines.get(line) else {
            return;
        };
        let parts = found.parts.iter().map(|part| *part as usize).collect();
        self.select(Selection::Parts(parts), false, cx);
        self.tables.line_to_show = Some(line);
    }

    /// Lets the side and the line follow a part that has just been selected.
    pub(crate) fn assembly_follows(&mut self) {
        let Some(&part) = self.selected_parts().first() else {
            return;
        };
        let side = self.design.board.footprints.get(part).map(|part| part.side);
        let Some((assembly, side)) = self.assembly.as_mut().zip(side) else {
            return;
        };
        assembly.side = side;
        self.list_parts();
        let first = self
            .line_at()
            .and_then(|line| self.bom.list.lines[line].references.first().cloned());
        if let Some(assembly) = &mut self.assembly {
            assembly.at = first.or(assembly.at.take());
        }
    }

    /// The lines in the order that the table shows them, or all when the table is not on show.
    fn line_order(&self) -> Vec<usize> {
        let shown = self.tables.lines_of(self.bom.made);
        match shown.filter(|_| self.settings.layout.is_seen(Panel::Tables)) {
            Some(rows) => rows.iter().map(|row| *row as usize).collect(),
            None => (0..self.bom.list.lines.len()).collect(),
        }
    }
}
