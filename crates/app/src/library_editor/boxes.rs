//! Boxes side by side in the properties panel, each under its name, with what is wrong with what was typed under them.

use gpui::{Div, ParentElement, Styled, div, px};

use crate::theme::Theme;

/// The boxes with their names, and the reason the last thing typed was refused, if it was.
pub(crate) fn labelled_boxes(boxes: Vec<(&'static str, Div)>, wrong: Option<String>, theme: &Theme) -> Div {
    let named = boxes.into_iter().map(|(name, body)| {
        let name = div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.)).child(name);
        div().flex_1().min_w_0().child(name).child(body)
    });
    div()
        .mb(px(6.))
        .child(div().flex().gap(px(6.)).children(named))
        .children(wrong.map(|why| div().mt(px(4.)).text_color(theme.err).child(why)))
}
