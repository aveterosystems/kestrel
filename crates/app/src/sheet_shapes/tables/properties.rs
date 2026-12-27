//! The rows and columns of a table and how its lines are drawn, in the properties.

use ecad_edit::schematic::{Along, with_count};
use ecad_model::{Nm, SchFill, Table, TableLine};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::super::{
    figures::Figure,
    looks::{Look, Looks, plain},
    section::same,
};
use crate::{colouring::Coloured, widgets::chip, workspace::Workspace};

/// The two kinds of lines a table has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableLineKind {
    /// Round the table and its first row.
    Border,
    /// Between the cells.
    Inner,
}

impl TableLineKind {
    fn of(self, table: &mut Table) -> &mut TableLine {
        match self {
            Self::Border => &mut table.border,
            Self::Inner => &mut table.separators,
        }
    }
}

fn looks(line: TableLine) -> Looks {
    Looks {
        width: line.width,
        style: line.style,
        colour: line.colour,
        fill: SchFill::None,
    }
}

impl Workspace {
    /// What the properties show while a new table follows the pointer.
    pub(crate) fn next_table_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        self.new_in_hand()?;
        let sections = self.table_sections(window, cx)?;
        let heading = self.heading("New table", "On this sheet", vec![]);
        Some(std::iter::once(heading).chain(sections).collect())
    }

    /// All about the table that is on show, and about its cells that are selected. `None` when none is.
    pub(crate) fn table_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let shown = self.table_on_show()?;
        let table = &shown.table;
        let sizes = |along, sizes: &[Nm]| same(&shown.chosen(along), |&n| sizes[n]);
        let figures = [
            (Figure::TableRows, Some(table.rows.len() as Nm)),
            (Figure::RowHeight, sizes(Along::Rows, &table.rows)),
            (Figure::TableColumns, Some(table.columns.len() as Nm)),
            (Figure::ColumnWidth, sizes(Along::Columns, &table.columns)),
        ];
        let rows = figures.map(|(what, now)| self.sheet_figure_row(what, now, window, cx));
        let about = self.section("Rows and columns", "", rows.into(), window, cx);
        let text = if shown.cells.is_empty() {
            let rows = self.letter_rows(window, cx);
            self.section("Text", "", rows, window, cx)
        } else {
            self.text_section(window, cx)
        };
        let mut out = match shown.cells.is_empty() {
            true => vec![about, text],
            false => vec![text, about],
        };
        out.extend(self.looks_section(window, cx));
        out.push(self.lines_section(TableLineKind::Border, table, window, cx));
        out.push(self.lines_section(TableLineKind::Inner, table, window, cx));
        Some(out)
    }

    fn lines_section(
        &mut self,
        kind: TableLineKind,
        table: &Table,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = table.shown;
        let (title, width, coloured, line, chips) = match kind {
            TableLineKind::Border => (
                "Border",
                Figure::BorderWidth,
                Coloured::TableLines(kind),
                table.border,
                [("Outside", shown.outside), ("Header", shown.header)],
            ),
            TableLineKind::Inner => (
                "Lines between cells",
                Figure::InnerWidth,
                Coloured::TableLines(kind),
                table.separators,
                [("Rows", shown.rows), ("Columns", shown.columns)],
            ),
        };
        let chip = |(name, on): (&'static str, bool)| {
            chip(
                SharedString::from(format!("tablelines {name}")),
                name,
                Some(on),
                &self.theme,
            )
            .debug_selector(move || format!("lines {name}"))
            .on_click(cx.listener(move |this, _, _, cx| this.show_table_lines(name, !on, cx)))
        };
        let chips = div().flex().gap(px(5.)).pt(px(5.)).pb(px(3.)).children(chips.map(chip));
        let mut rows = vec![
            chips.into_any_element(),
            self.sheet_figure_row(width, Some(line.width), window, cx),
        ];
        let set = move |this: &mut Self, look, cx: &mut Context<Self>| this.give_table_line(kind, look, false, cx);
        rows.push(self.style_row(&[looks(line)], set, cx));
        rows.push(self.colour_row("Colour", coloured, Some(line.colour), cx));
        self.section(title, "", rows, window, cx)
    }

    /// Shows or hides lines, by the name of their switch.
    fn show_table_lines(&mut self, name: &'static str, on: bool, cx: &mut Context<Self>) {
        let Some(mut table) = self.table_on_show().map(|shown| shown.table) else {
            return;
        };
        let shown = &mut table.shown;
        *match name {
            "Outside" => &mut shown.outside,
            "Header" => &mut shown.header,
            "Rows" => &mut shown.rows,
            _ => &mut shown.columns,
        } = on;
        if let Err(why) = self.make_table(table, false, cx) {
            self.flash(why, cx);
        }
    }

    /// Changes one thing about the lines of a kind.
    pub(crate) fn give_table_line(&mut self, kind: TableLineKind, look: Look, by_slider: bool, cx: &mut Context<Self>) {
        let Some(mut table) = self.table_on_show().map(|shown| shown.table) else {
            return;
        };
        let line = kind.of(&mut table);
        let new = looks(*line).with(look);
        *line = TableLine {
            width: new.width,
            style: new.style,
            colour: new.colour,
        };
        if let Err(why) = self.make_table(table, by_slider, cx) {
            self.flash(why, cx);
        }
    }

    /// The colour that lines of a table were given.
    pub(crate) fn table_line_colour(&self, kind: TableLineKind) -> Option<u32> {
        kind.of(&mut self.table_on_show()?.table).colour.map(plain)
    }

    /// Gives the table another number of rows or columns, or those that are selected another size.
    pub(in crate::sheet_shapes) fn size_table(
        &mut self,
        what: Figure,
        to: Nm,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(shown) = self.table_on_show() else {
            return Ok(());
        };
        let mut table = shown.table.clone();
        match what {
            Figure::TableRows => table = with_count(&table, Along::Rows, to as usize),
            Figure::TableColumns => table = with_count(&table, Along::Columns, to as usize),
            Figure::RowHeight => shown.chosen(Along::Rows).into_iter().for_each(|n| table.rows[n] = to),
            _ => shown
                .chosen(Along::Columns)
                .into_iter()
                .for_each(|n| table.columns[n] = to),
        }
        self.make_table(table, false, cx)
    }
}
