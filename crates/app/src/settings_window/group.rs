//! Settings that belong together, under one heading, and beside them a drawing of what they change.

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::Row;
use crate::{figures::Figure, theme::Theme, widgets::heading};

/// How wide the drawing beside settings is.
pub(crate) const WIDE: f32 = 300.;

/// The least room for the settings beside a drawing. With less they go below it.
const ROOM: f32 = 340.;

/// Settings that belong together, under one heading.
pub(crate) struct Group {
    pub(super) name: SharedString,
    pub(super) rows: Vec<Row>,
    drawing: Option<AnyElement>,
}

impl Group {
    pub(crate) fn new(name: impl Into<SharedString>, rows: Vec<Row>) -> Self {
        Self {
            name: name.into(),
            rows,
            drawing: None,
        }
    }

    /// Has a drawing at its left that shows what is chosen.
    pub(crate) fn drawn(self, figure: Figure) -> Self {
        self.beside(figure.show(WIDE))
    }

    /// The same with a drawing that has something on it.
    pub(crate) fn beside(mut self, drawing: AnyElement) -> Self {
        self.drawing = Some(drawing);
        self
    }

    pub(super) fn view(self, is_first: bool, theme: &Theme) -> AnyElement {
        let rows = div()
            .flex_1()
            .min_w(px(ROOM))
            .children(self.rows.into_iter().map(|row| row.view(theme)));
        let body = match self.drawing {
            None => rows,
            Some(drawing) => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(24.))
                .gap_y(px(8.))
                .pt(px(4.))
                .child(drawing)
                .child(rows),
        };
        div()
            .pb(px(14.))
            .when(!is_first, |s| s.border_t_1().border_color(theme.line))
            .child(heading(self.name))
            .child(body)
            .into_any_element()
    }
}
