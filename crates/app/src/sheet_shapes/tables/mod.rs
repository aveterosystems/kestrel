//! Tables on a sheet. A new one follows the pointer until it is put down. A click selects a table, and another click one
//! of its cells.
//!
//! - `properties`: the rows, columns and lines of a table, in the properties
//! - `cells`: selecting cells and typing in them
//! - `menu`: what a right click offers for rows, columns and cells

mod cells;
mod menu;
mod properties;

pub(crate) use properties::TableLineKind;

use ecad_edit::schematic::{Along, New, Setting, SheetItem, new_table};
use ecad_model::{HAlign, MM, Table, TextStyle, VAlign};
use ecad_nets::Item;
use gpui::Context;

use crate::{sheet_tools::usual_style, workspace::Workspace};

/// The one table that the selection is about, or the new one that follows the pointer.
pub(super) struct ShownTable {
    pub item: SheetItem,
    pub table: Table,
    /// The cells that are selected. None when the table is as a whole.
    pub cells: Vec<usize>,
}

impl ShownTable {
    /// The rows or columns of the cells that are selected, or all of them.
    fn chosen(&self, along: Along) -> Vec<usize> {
        let count = match along {
            Along::Rows => self.table.rows.len(),
            Along::Columns => self.table.columns.len(),
        };
        let has = |n: &usize| self.cells.iter().any(|&cell| self.lines_of(cell, along).contains(n));
        (0..count).filter(|n| self.cells.is_empty() || has(n)).collect()
    }

    /// The rows or columns that a cell covers.
    fn lines_of(&self, cell: usize, along: Along) -> std::ops::Range<usize> {
        let ((row, column), (across, down)) = (self.table.place_of(cell), self.table.cells[cell].span);
        let (first, count) = match along {
            Along::Rows => (row, down),
            Along::Columns => (column, across),
        };
        first..first + count.max(1) as usize
    }
}

impl Workspace {
    /// Has a new table follow the pointer.
    pub(crate) fn carry_table(&mut self, cx: &mut Context<Self>) {
        if !self.can_draft() {
            return self.flash("Switch to the schematic first.", cx);
        }
        self.put_back(cx);
        self.tool = "select";
        let style = TextStyle {
            h: HAlign::Left,
            v: VAlign::Middle,
            ..usual_style()
        };
        let table = new_table(3, 3, (254 * MM / 10, 508 * MM / 100), style);
        self.carry_once(|at| New::Table(Table { at, ..table }), cx);
    }

    /// `None` when the selection is about anything else, or about several tables.
    pub(super) fn table_on_show(&self) -> Option<ShownTable> {
        let (schematic, items) = self.things_on_show();
        let of = |item: &SheetItem| match item.item {
            Item::Table(n) | Item::Cell(n, _) => Some((item.sheet, n)),
            _ => None,
        };
        let (sheet, n) = of(items.first()?)?;
        if !items.iter().all(|item| of(item) == Some((sheet, n))) {
            return None;
        }
        let cell = |item: &SheetItem| match item.item {
            Item::Cell(_, cell) => Some(cell as usize),
            _ => None,
        };
        let table = schematic.sheets.get(sheet as usize)?.tables.get(n as usize)?.clone();
        Some(ShownTable {
            item: SheetItem {
                sheet,
                item: Item::Table(n),
            },
            cells: items
                .iter()
                .filter_map(cell)
                .filter(|&n| n < table.cells.len())
                .collect(),
            table,
        })
    }

    /// Makes the table on show another one, or says why not.
    fn make_table(&mut self, table: Table, by_slider: bool, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(shown) = self.table_on_show().filter(|shown| shown.table != table) else {
            return Ok(());
        };
        self.try_each(vec![(shown.item, Setting::Table(Box::new(table)))], by_slider, cx)
    }
}
