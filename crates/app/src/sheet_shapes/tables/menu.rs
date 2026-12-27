//! What a right click on a table offers: rows and columns to insert and delete, and cells to merge.

use ecad_edit::schematic::{Along, merged, unmerged, with_line, without_lines};
use ecad_model::{Point, Table};
use gpui::Context;

use super::ShownTable;
use crate::{overlays::MenuLine, workspace::Workspace};

impl Workspace {
    /// The lines about the cells that are selected, or the one at a place in the table that is. In groups: typing and
    /// merging, inserting, and deleting.
    pub(crate) fn table_lines(&self, at: Option<Point>) -> [Vec<Option<MenuLine>>; 3] {
        let shown = self.table_on_show().filter(|_| self.why_locked().is_none());
        let here = |mut shown: ShownTable| {
            if shown.cells.is_empty() {
                shown.cells.push(shown.table.cell_at(at?)?);
            }
            Some(shown)
        };
        let Some(shown) = shown.and_then(here) else {
            return Default::default();
        };
        let cells = shown.cells.clone();
        let line = |name: &str, to: Option<Table>| {
            Some(MenuLine::new(name, move |this: &mut Self, _, cx| {
                this.table_from_menu(to.as_ref(), cx)
            }))
        };
        let mut about = vec![];
        if let [cell] = cells[..] {
            about.push(Some(MenuLine::new("Edit text", move |this: &mut Self, window, cx| {
                this.type_in_cell(cell, window, cx);
            })));
        } else {
            about.push(line("Merge cells", Some(merged(&shown.table, &cells))));
        }
        if cells.iter().any(|&cell| shown.table.cells[cell].span != (1, 1)) {
            about.push(line("Unmerge cells", Some(unmerged(&shown.table, &cells))));
        }
        let (rows, columns) = (shown.chosen(Along::Rows), shown.chosen(Along::Columns));
        let insert = |name, along, lines: &[usize], after: bool| {
            let like = *if after { lines.last() } else { lines.first() }?;
            let at = like + usize::from(after);
            line(name, Some(with_line(&shown.table, along, at, like)))
        };
        let delete = |one: &str, along, lines: &[usize]| {
            let name = match lines.len() {
                1 => format!("Delete {one}"),
                many => format!("Delete {many} {one}s"),
            };
            line(
                &name,
                without_lines(&shown.table, along, &lines.iter().copied().collect()),
            )
        };
        [
            about,
            vec![
                insert("Insert row above", Along::Rows, &rows, false),
                insert("Insert row below", Along::Rows, &rows, true),
                insert("Insert column before", Along::Columns, &columns, false),
                insert("Insert column after", Along::Columns, &columns, true),
            ],
            vec![
                delete("row", Along::Rows, &rows),
                delete("column", Along::Columns, &columns),
            ],
        ]
    }

    /// Makes the table on show what a line of the menu worked out. `None` would leave nothing of it.
    fn table_from_menu(&mut self, table: Option<&Table>, cx: &mut Context<Self>) {
        let Some(table) = table else {
            return self.flash("That is all of the table. Delete the table itself.", cx);
        };
        let on = self.table_on_show().map(|shown| shown.item);
        if let Err(why) = self.make_table(table.clone(), false, cx) {
            return self.flash(why, cx);
        }
        match (self.table_on_show(), on) {
            // Without the cells that were selected, it is the table that stays.
            (None, Some(item)) => self.select(self.selection_of(&[item]), false, cx),
            // Merged cells are one from here on.
            (Some(shown), _) if !shown.cells.is_empty() => {
                let is_open = |&cell: &usize| !shown.table.cells[cell].is_covered();
                let open: Vec<_> = shown.cells.iter().copied().filter(is_open).collect();
                self.select(self.cells_selected(shown.item, &open), false, cx);
            }
            _ => {}
        }
    }
}
