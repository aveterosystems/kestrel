//! One thing said of how the checks stand, and the small shape before it.

use gpui::{Div, Hsla, ParentElement, Styled, div, px};

use crate::widgets::{icon, icons};

pub(crate) struct CheckMark {
    pub colour: Hsla,
    pub shape: MarkShape,
    /// How many errors or warnings there are.
    pub count: Option<usize>,
    pub words: String,
}

/// Errors and warnings differ by their shape as well as by their colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkShape {
    Dot,
    Triangle,
    Ring,
}

impl CheckMark {
    /// How the checks stand as a whole, with nothing to count.
    pub(super) fn state(colour: Hsla, words: String) -> Self {
        Self {
            colour,
            shape: MarkShape::Ring,
            count: None,
            words,
        }
    }

    /// Its shape with `words` behind it.
    pub(crate) fn with(&self, words: String) -> Div {
        let shape = match self.shape {
            MarkShape::Dot => ring(self.colour).bg(self.colour),
            MarkShape::Ring => ring(self.colour),
            MarkShape::Triangle => div().text_color(self.colour).child(icon(icons::WARNING).size(px(12.))),
        };
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .child(shape)
            .child(words)
    }
}

/// How something stands, by its colour.
pub(crate) fn ring(colour: Hsla) -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(8.))
        .rounded(px(4.))
        .border_2()
        .border_color(colour)
}
