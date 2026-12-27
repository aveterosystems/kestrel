//! The Assistant panel: the conversation, or how to begin one, and the box to ask in.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::Account;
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
        if self.assistant.asks_when_ready && self.can_ask() {
            self.ask_assistant(window, cx);
        }
        if self.has_ask_box() {
            self.show_hint(window, cx);
            self.list_conversations(cx);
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
            .track_focus(&self.assistant_focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(!is_new, |s| s.child(self.talk_title(cx)))
            .child(body)
            .children(self.waiting_card(cx))
            .when(is_new && self.has_ask_box(), |s| s.child(self.sent_line(cx)))
            .when(self.has_ask_box(), |s| s.child(self.ask_box(window, cx)))
            .when(!self.settings.assistant, |s| s.child(self.switch_on_part(cx)))
            .into_any_element()
    }

    /// The first question, as the name of the conversation, and a way to a new one.
    fn talk_title(&self, cx: &mut Context<Self>) -> Div {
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
                    .child(self.assistant.talk.title().unwrap_or_default()),
            )
            .child(new)
    }

    /// What the folded panel says beside its name.
    pub(crate) fn assistant_in_short(&self) -> String {
        match self.assistant.talk.is_busy() {
            true if self.is_waiting_for_user() => "Waiting for you".to_owned(),
            true => "Working".to_owned(),
            false => String::new(),
        }
    }
}
