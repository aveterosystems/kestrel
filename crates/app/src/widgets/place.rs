//! Putting things at a place in the window.

use gpui::{Bounds, Pixels, Styled, div, px};

use crate::layout::Rect;

/// Puts something at a place in the window.
pub(crate) fn place(rect: Rect) -> gpui::Div {
    div()
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.w))
        .h(px(rect.h))
}

pub(crate) fn rect(bounds: Bounds<Pixels>) -> Rect {
    Rect::new(
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    )
}
