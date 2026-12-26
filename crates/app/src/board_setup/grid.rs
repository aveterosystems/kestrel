//! The tables and notes a page is made of.

use ecad_model::Nm;
use gpui::{AnyElement, Div, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use crate::{settings::Unit, theme::Theme, widgets::rows::cells};

/// Draws the pages.
pub(super) struct Page<'a> {
    pub theme: &'a Theme,
    pub unit: Unit,
}

impl Page<'_> {
    pub(super) fn show(&self, length: Option<Nm>) -> String {
        length.map_or("–".to_owned(), |length| self.unit.show(length as f64, 3))
    }

    pub(super) fn note(&self, text: impl Into<gpui::SharedString>) -> AnyElement {
        div()
            .px(px(9.))
            .pt(px(8.))
            .max_w(px(520.))
            .text_color(self.theme.ink3)
            .child(text.into())
            .into_any_element()
    }

    /// The first `words` columns hold names. The rest hold figures, and stand to the right.
    pub(super) fn grid<Cell: IntoElement>(&self, titles: &[&str], words: usize, rows: Vec<Vec<Cell>>) -> AnyElement {
        let titles = titles.iter().map(|title| (*title).to_owned()).collect();
        div()
            .id("grid")
            .role(Role::Grid)
            .px(px(9.))
            .child(line(titles, words).text_color(self.theme.ink3))
            .children(rows.into_iter().map(|row| line(row, words)))
            .into_any_element()
    }
}

/// One line of a table. The first `words` cells hold names.
pub(super) fn line<Cell: IntoElement>(row: Vec<Cell>, words: usize) -> Div {
    let wide = |i| if i < words { 150. } else { -74. };
    let row = row
        .into_iter()
        .enumerate()
        .map(|(i, cell)| (wide(i), cell.into_any_element()));
    cells(row.collect()).h(px(28.))
}
