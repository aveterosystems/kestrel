//! Putting things at a place in the window.

use gpui::{Bounds, Pixels, Styled, div, px};

use crate::layout::Rect;

/// Puts something at a place in the window.
pub fn place(r: Rect) -> gpui::Div {
    div().absolute().left(px(r.x)).top(px(r.y)).w(px(r.w)).h(px(r.h))
}

pub fn rect(b: Bounds<Pixels>) -> Rect {
    Rect::new(
        b.origin.x.into(),
        b.origin.y.into(),
        b.size.width.into(),
        b.size.height.into(),
    )
}
