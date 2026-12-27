//! The Assistant panel: the conversation, or how to begin one, and the box to ask in.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{Account, conversation::What};
use crate::{
    panels::section::scroller,
    widgets::{icon_button, icons, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn assistant_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if matches!(self.assistant.account, Account::Unknown) {
            self.look_for_account(false, cx);
        }
        let is_new = self.assistant.talk.items.is_empty();
        let body = match is_new {
            true => {
                let scroll = self.scroll("assistant start");
                let page = self.assistant_start(cx).px(px(14.)).pb(px(14.));
                scroller("assistant start", &scroll, page)
            }
            false => self.conversation(window, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(!is_new, |s| s.child(self.talk_title(cx)))
            .child(body)
            .when(self.can_ask(), |s| s.child(self.ask_box(window, cx)))
            .into_any_element()
    }

    /// The first question, as the name of the conversation, and a way to a new one.
    fn talk_title(&self, cx: &mut Context<Self>) -> Div {
        let first = self.assistant.talk.items.iter().find_map(|item| match &item.what {
            What::Message(message) => Some(message.words.clone()),
            _ => None,
        });
        let new = icon_button("newtalk", "New conversation", icons::PLUS, true, &self.theme)
            .tooltip(tip(&self.theme, "New conversation", String::new()))
            .on_click(cx.listener(|this, _, window, cx| this.start_over(window, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(30.))
            .pl(px(14.))
            .pr(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(first.unwrap_or_default().replace('\n', " ")),
            )
            .child(new)
    }

    /// What the folded panel says beside its name.
    pub(crate) fn assistant_in_short(&self) -> String {
        match self.assistant.talk.is_busy() {
            true => "Working".to_owned(),
            false => String::new(),
        }
    }
}
