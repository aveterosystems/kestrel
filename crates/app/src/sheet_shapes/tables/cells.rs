//! Selecting the cells of a table, and typing in them one after the other.

use ecad_edit::schematic::{SheetItem, cells_between};
use ecad_model::{Point, Rect, Table};
use ecad_nets::Item;
use gpui::{Context, Window};

use crate::{
    drafting::Word,
    sheet_tools::Naming,
    workspace::{Selection, Workspace},
};

/// The cell beside another one, on the side that an arrow key points to.
fn beside(table: &Table, cell: usize, key: &str) -> Option<usize> {
    let Rect { min, max } = table.cell_area(cell);
    let at = match key {
        "Left" => Point::new(min.x - 1, min.y + 1),
        "Right" => Point::new(max.x + 1, min.y + 1),
        "Up" => Point::new(min.x + 1, min.y - 1),
        "Down" => Point::new(min.x + 1, max.y + 1),
        _ => return None,
    };
    table.cell_at(at)
}

impl Workspace {
    /// Whether cells of tables are selected and nothing else.
    pub(crate) fn has_only_cells(&self) -> bool {
        let chosen = self.chosen_on_sheets();
        !chosen.is_empty() && chosen.iter().all(|on| matches!(on.item, Item::Cell(..)))
    }

    /// A click on a table that is selected, or in which cells are, means the cell there. With `among_cells` only the
    /// latter.
    pub(crate) fn cell_meant(&self, item: Item, at: Point, among_cells: bool) -> Item {
        let shown = self.table_on_show().filter(|shown| shown.item.item == item);
        let shown = shown.filter(|shown| !among_cells || !shown.cells.is_empty());
        match (item, shown.and_then(|shown| shown.table.cell_at(at))) {
            (Item::Table(n), Some(cell)) => Item::Cell(n, cell as u32),
            _ => item,
        }
    }

    /// The cells in a box that was drawn while some of the table round it were selected.
    pub(crate) fn cells_in_box(&self, area: Rect) -> Option<Selection> {
        let shown = self.table_on_show().filter(|shown| !shown.cells.is_empty())?;
        let (from, to) = (shown.table.cell_at(area.min)?, shown.table.cell_at(area.max)?);
        Some(self.cells_selected(shown.item, &cells_between(&shown.table, from, to)))
    }

    pub(super) fn cells_selected(&self, table: SheetItem, cells: &[usize]) -> Selection {
        let Item::Table(n) = table.item else {
            return Selection::Nothing;
        };
        let cell = |&cell: &usize| (self.sheet as u32, Item::Cell(n, cell as u32));
        Selection::on_sheets(cells.iter().map(cell).collect())
    }

    /// Opens the box to type in the cell at a place of a table.
    pub(in crate::sheet_shapes) fn type_in_cell_at(
        &mut self,
        table: SheetItem,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.select(self.selection_of(&[table]), false, cx);
        let cell = self.table_on_show().and_then(|shown| shown.table.cell_at(at));
        cell.is_some_and(|cell| self.type_in_cell(cell, window, cx))
    }

    /// Opens the box for what the selected cell says. False when not one cell is.
    pub(crate) fn type_in_selected_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.table_on_show().as_ref().map(|shown| &shown.cells[..]) {
            Some(&[cell]) => self.type_in_cell(cell, window, cx),
            _ => false,
        }
    }

    /// Selects a cell of the table on show, and opens the box for what it says.
    pub(super) fn type_in_cell(&mut self, cell: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(shown) = self.table_on_show().filter(|_| self.can_draft()) else {
            return false;
        };
        self.select(self.cells_selected(shown.item, &[cell]), false, cx);
        let [item] = self.chosen_on_sheets()[..] else {
            return false;
        };
        let words = self
            .words_of(&Word::Text, item)
            .unwrap_or_default()
            .replace("\\n", "\n");
        let at = shown.table.cell_area(cell).min;
        self.ask_name(at, &words, Naming::Words(item), window, cx);
        true
    }

    /// Tab enters what was typed in a cell and goes on with the next one, or the one before. False when no cell is typed
    /// in.
    pub(crate) fn tab_in_cells(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Item::Cell(_, cell)) = self.item_typed_in() else {
            return false;
        };
        self.leave_name_box(window, cx);
        let Some(shown) = self.table_on_show() else { return true };
        let is_open = |n: &usize| !shown.table.cells[*n].is_covered();
        let next = match back {
            true => (0..cell as usize).rev().find(is_open),
            false => (cell as usize + 1..shown.table.cells.len()).find(is_open),
        };
        if let Some(next) = next {
            self.type_in_cell(next, window, cx);
        }
        true
    }

    /// An arrow key goes from the selected cell to the one beside it, and stays at the edge.
    pub(crate) fn step_to_cell(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(shown) = self.table_on_show() else {
            return false;
        };
        let (&[cell], true) = (&shown.cells[..], ["Left", "Right", "Up", "Down"].contains(&key)) else {
            return false;
        };
        if let Some(next) = beside(&shown.table, cell, key) {
            self.select(self.cells_selected(shown.item, &[next]), false, cx);
        }
        true
    }
}
