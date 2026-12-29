//! Drawing the rows of the conversation.

use gpui::{
    AnyElement, Context, Div, Hsla, IntoElement, ParentElement, ScrollEvent, Styled, Window, div, prelude::*, px,
};

use super::{
    Item, Message, State, What,
    following::is_near,
    rows::{Row, rows},
};
use crate::{
    assistant::start::grey,
    panels::section::scroller,
    widgets::{floating, icons, link, press, turned},
    workspace::Workspace,
};

/// Above and below the conversation, in points.
const EDGE: (f32, f32) = (4., 14.);

impl Workspace {
    /// The conversation, and the way back to its end for someone who reads further up.
    pub(in crate::assistant) fn conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("assistant");
        // So high that the last message can go to the top, whatever comes under it.
        let room = f32::from(scroll.bounds().size.height) - EDGE.0 - EDGE.1;
        let now = cx.background_executor().now();
        let turns = rows(&self.assistant.talk, &self.assistant.open_work, now);
        let last = turns.len().saturating_sub(1);
        let mut body = div().flex().flex_col().gap(px(20.)).px(px(14.));
        body = body.pt(px(EDGE.0)).pb(px(EDGE.1));
        for (at, turn) in turns.iter().enumerate() {
            let mut rows = div().flex().flex_col().flex_none().gap(px(10.));
            for row in turn {
                rows = rows.child(self.row(row, window, cx));
            }
            let is_last = at == last;
            body = body.child(
                rows.children(is_last.then(|| self.proposal_card(cx)).flatten())
                    .children(is_last.then(|| self.go_on_button(cx)).flatten())
                    .when(is_last, |s| s.min_h(px(room.max(0.)))),
            );
        }
        let is_away = !is_near(&scroll);
        scroller("assistant", &scroll, body)
            .flex()
            .flex_col()
            .on_scroll(cx.listener(|this, e: &ScrollEvent, window, _| {
                let scroll = this.scroll("assistant");
                let by = e.delta.pixel_delta(window.line_height()).y;
                this.assistant.following.wheeled(by, &scroll);
            }))
            .when(is_away, |s| s.child(self.way_to_the_end(cx)))
    }

    fn way_to_the_end(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let button = press("toend", "Go to the end", theme)
            .justify_center()
            .size(px(28.))
            .child(turned(icons::UP, 180.).size(px(16.)))
            .on_click(cx.listener(|this, _, _, cx| {
                let scroll = this.scroll("assistant");
                this.assistant.following.begin(&scroll);
                cx.notify();
            }));
        let pill = floating(theme, 14.).occlude().child(button);
        div()
            .absolute()
            .bottom(px(8.))
            .w_full()
            .flex()
            .justify_center()
            .child(pill)
    }

    fn row(&self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Message(item, message) => self.message(item, message, cx).into_any_element(),
            Row::Handover { id, from, to } => self.handover(*id, from, to).into_any_element(),
            Row::Plan(item) => self.said(item, window, cx),
            Row::Work(work) => self.work(work, window, cx).into_any_element(),
        }
    }

    /// What is said to the user, which is no step of the work.
    pub(super) fn said(&self, item: &Item, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        match &item.what {
            What::Answer(text) => self.text(item.id, &text.words.blocks, cx).into_any_element(),
            What::PastFailure(words) => div().text_color(theme.err).child(words.clone()).into_any_element(),
            What::Questions(questions) => self.answered_questions(item, questions).into_any_element(),
            What::Plan(plan) => self.plan_card(plan, window, cx).into_any_element(),
            What::Notice(words) => grey(words.clone(), theme).into_any_element(),
            What::Failure(kind, why) => self.failure(item, *kind, why, cx).into_any_element(),
            What::Message(message) => self.message(item, message, cx).into_any_element(),
            What::Step(_) | What::PastStep(_) | What::Thought(_) => self.step(item, false, window, cx),
        }
    }

    fn message(&self, item: &Item, message: &Message, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let chip = |name: &String| {
            div()
                .flex_none()
                .self_start()
                .max_w_full()
                .truncate()
                .px(px(7.))
                .rounded(px(6.))
                .bg(theme.thumb)
                .text_color(theme.ink2)
                .text_size(px(12.))
                .child(crate::widgets::marked(name.clone()))
        };
        let said = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .bg(theme.raised)
            .when(item.state == State::Waiting, |s| s.text_color(theme.ink2))
            .children(message.about.as_ref().map(chip))
            .child(div().child(message.words.clone()));
        let note = match item.state {
            State::Waiting => Some("Waiting. It's read after this step or answer."),
            State::Stopped if message.began.is_none() => Some("This wasn't read."),
            _ if message.is_steer => Some("Read while it worked"),
            _ => None,
        };
        let id = item.id;
        let again = (item.state == State::Stopped && message.began.is_none()).then(|| {
            link(("again", id), "Send again", theme).on_click(cx.listener(move |this, _, _, cx| this.ask_again(id, cx)))
        });
        let note = note.map(|words| {
            let line = div().flex().flex_wrap().gap_x(px(6.)).px(px(10.)).text_size(px(12.));
            line.child(grey(words, theme).min_w_0()).children(again)
        });
        div().flex().flex_col().gap(px(4.)).child(said).children(note)
    }
}

/// Marks what is being done.
pub(super) fn dot(colour: Hsla) -> Div {
    div().size(px(6.)).rounded(px(3.)).bg(colour)
}
