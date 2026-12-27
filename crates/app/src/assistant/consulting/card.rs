//! What the assistant needs of the user, over the box to ask in: a question to answer, or a datasheet to get. All of it
//! stands in this one frame.

use gpui::{Context, Div, ParentElement, Styled, div, prelude::*, px};
use gpui_base::Scrollbar;

use crate::{widgets::follows, workspace::Workspace};

/// How high it gets before it scrolls, so that some of the conversation stays in sight.
const HIGH: f32 = 320.;
/// Where it is scrolled to is kept under this name.
pub(super) const SCROLL: &str = "waiting for the user";

impl Workspace {
    /// Nothing while the assistant can go on by itself.
    pub(in crate::assistant) fn waiting_card(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let scroll = self.scroll(SCROLL);
        let line = self.theme.line;
        let mut all: Vec<Div> = self.open_question(cx).into_iter().collect();
        all.extend(self.wanted_documents(cx));
        if all.is_empty() {
            return None;
        }
        let all = all
            .into_iter()
            .enumerate()
            .map(|(at, part)| part.when(at > 0, |s| s.border_t_1().border_color(line)));
        let page = div().id(SCROLL).w_full().min_h_0().max_h(px(HIGH)).overflow_y_scroll();
        let card = div()
            .relative()
            // In a low window it shrinks, so that the box below stays in sight.
            .flex()
            .flex_col()
            .min_h_0()
            .mx(px(8.))
            .mb(px(6.))
            .rounded(px(10.))
            .border_1()
            .border_color(line)
            .child(follows(page, &scroll, div().w_full().children(all)))
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)));
        Some(card)
    }
}
