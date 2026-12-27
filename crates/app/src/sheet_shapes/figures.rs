//! The boxes in the properties for figures of what is on a sheet: the width of drawn lines, the height of letters, and
//! the size of pictures and tables.

use ecad_edit::schematic::MOST_ROWS;
use ecad_model::Nm;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use super::{letters::Lettering, looks::Look, tables::TableLineKind};
use crate::{
    editing::{amount, typed::new_box},
    settings::Unit,
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Figure {
    LineWidth,
    TextHeight,
    PictureWidth,
    PictureHeight,
    TableRows,
    TableColumns,
    /// Of the columns with selected cells, or of all.
    ColumnWidth,
    RowHeight,
    /// Of the lines round a table.
    BorderWidth,
    /// Of those between its cells.
    InnerWidth,
}

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::LineWidth => "Line width",
            Self::TextHeight => "Text height",
            Self::PictureWidth => "Picture width",
            Self::PictureHeight => "Picture height",
            Self::TableRows => "Table rows",
            Self::TableColumns => "Table columns",
            Self::ColumnWidth => "Column width",
            Self::RowHeight => "Row height",
            Self::BorderWidth => "Border width",
            Self::InnerWidth => "Inner line width",
        }
    }

    /// What it is called in a section that says the rest.
    fn short_name(self) -> &'static str {
        match self {
            Self::TextHeight | Self::PictureHeight | Self::RowHeight => "Height",
            Self::TableRows => "Rows",
            Self::TableColumns => "Columns",
            _ => "Width",
        }
    }

    fn is_count(self) -> bool {
        matches!(self, Self::TableRows | Self::TableColumns)
    }

    /// Lines of no width have the usual one.
    fn is_line(self) -> bool {
        matches!(self, Self::LineWidth | Self::BorderWidth | Self::InnerWidth)
    }

    /// Why it can't be that.
    fn check(self, figure: Nm) -> Result<Nm, String> {
        match (self, figure) {
            (Self::TextHeight, 1_000..=250_000_000) => Ok(figure),
            (Self::TextHeight, _) => Err("The text height must be 0.001 to 250 mm.".into()),
            _ if self.is_line() && !(0..=25_400_000).contains(&figure) => Err("A line is up to 25.4 mm wide.".into()),
            _ if self.is_count() && !(1..=MOST_ROWS as Nm).contains(&figure) => {
                Err("A table can have 1 to 200 rows and columns.".into())
            }
            // The step finds out about the others.
            _ => Ok(figure),
        }
    }

    /// What was typed as the figure it means. Nothing is the usual width of a line.
    fn read(self, words: &str, unit: Unit) -> Result<Nm, String> {
        let figure = match words {
            "" if self.is_line() => Ok(0),
            _ if self.is_count() => words.parse().map_err(|_| "Type a whole number.".to_owned()),
            _ => amount::length(words, unit).map_err(str::to_owned),
        };
        self.check(figure?)
    }
}

impl Workspace {
    /// The row for a figure, with what it is now. `None` for those that differ.
    pub(super) fn sheet_figure_row(
        &mut self,
        what: Figure,
        now: Option<Nm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (shown, empty) = match (what, now) {
            (_, None) => (String::new(), "Mixed"),
            (_, Some(0)) if what.is_line() => (String::new(), "Default"),
            (_, Some(..0)) if what.is_line() => (String::new(), "None"),
            (_, Some(count)) if what.is_count() => (count.to_string(), ""),
            (_, Some(length)) => (self.unit().show(length as f64, 3), ""),
        };
        let about = (self.drafting.revision, self.selection.clone());
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.sheet_figure_entered(what, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(what.name().into(), entered, window, cx);
        let theme = self.theme.clone();
        let unit = if what.is_count() { "" } else { self.unit().name() };
        let boxes = &mut self.sheet_shapes.figures;
        let body = boxes.show_in_row(&what, (shown, (empty, unit), about), make, &theme, window, cx);
        let refusal = refusal(boxes.wrong(&what), &theme);
        let body = div()
            .relative()
            .debug_selector(move || format!("box {}", what.name()))
            .child(body)
            .children(refusal);
        named(&theme, what.short_name(), body).into_any_element()
    }

    fn apply_sheet_figure(&mut self, what: Figure, length: Nm, cx: &mut Context<Self>) -> Result<(), String> {
        match what {
            Figure::LineWidth => self.give_look(Look::Width(length), false, cx),
            Figure::TextHeight => self.give_lettering(Lettering::Height(length), cx),
            Figure::PictureWidth | Figure::PictureHeight => return self.size_pictures(what, length, cx),
            Figure::BorderWidth => self.give_table_line(TableLineKind::Border, Look::Width(length), false, cx),
            Figure::InnerWidth => self.give_table_line(TableLineKind::Inner, Look::Width(length), false, cx),
            _ => return self.size_table(what, length, cx),
        }
        Ok(())
    }

    fn sheet_figure_entered(&mut self, what: Figure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.sheet_shapes.figures.typed(&what, cx) else {
            return;
        };
        if words == shown || about != (self.drafting.revision, self.selection.clone()) {
            return self.sheet_shapes.figures.fill(&what, shown, about, window, cx);
        }
        let length = what.read(&words, self.unit());
        match length.and_then(|length| self.apply_sheet_figure(what, length, cx).map(|()| length)) {
            Ok(length) => {
                let words = if length == 0 { String::new() } else { words };
                let now = (self.drafting.revision, self.selection.clone());
                self.sheet_shapes.figures.fill(&what, words, now, window, cx);
                // The next keys turn what follows the pointer.
                if !leaving && self.new_in_hand().is_some() {
                    self.panes_focus[0].focus(window, cx);
                }
            }
            Err(why) if leaving => {
                let name = what.name().to_lowercase();
                self.flash(format!("{why} The {name} wasn't changed."), cx);
                self.sheet_shapes.figures.fill(&what, shown, about, window, cx);
            }
            Err(why) => self.sheet_shapes.figures.refuse(&what, why),
        }
        cx.notify();
    }
}
