//! The tables and notes a page is made of.

use ecad_model::Nm;
use gpui::{AnyElement, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use crate::{settings::Unit, theme::Theme};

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
            .child(line(titles, words, 28.).text_color(self.theme.ink3))
            .children(rows.into_iter().map(|row| line(row, words, 28.)))
            .into_any_element()
    }
}

fn line<Cell: IntoElement>(cells: Vec<Cell>, words: usize, high: f32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .h(px(high))
        .children(cells.into_iter().enumerate().map(|(i, cell)| {
            div()
                .px(px(if i == 0 { 9. } else { 6. }))
                .w(px(if i < words { 150. } else { 74. }))
                .flex_none()
                .truncate()
                .when(i >= words, |s| s.text_right())
                .child(cell)
        }))
}
