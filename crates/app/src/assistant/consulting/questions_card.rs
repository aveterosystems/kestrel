//! The question that is open, over the box to ask in: what could be the answer, one row each. Another answer is typed
//! into the box.

use gpui::{Context, Div, IntoElement, ParentElement, Point, Styled, div, prelude::*, px};
use gpui_base::Scrollbar;

use crate::{
    assistant::{
        conversation::{Choice, Item, Questions, State},
        start::grey,
    },
    widgets::{follows, link, press, wash},
    workspace::Workspace,
};

/// How high it gets before it scrolls, so that some of the conversation stays in sight.
const HIGH: f32 = 320.;
/// Where it is scrolled to is kept under this name.
pub(super) const SCROLL: &str = "questions";

impl Workspace {
    /// The question to be answered next, if there is one.
    pub(in crate::assistant) fn questions_card(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let scroll = self.scroll(SCROLL);
        let theme = &self.theme;
        let questions = self.assistant.talk.open_questions()?;
        let (at, question) = questions.next()?;
        let count = questions.all.len();
        let place = (count > 1).then(|| grey(format!("{} of {count}", at + 1), theme).flex_none());
        let back = (at > 0).then(|| {
            link("questionback", "Back", theme).on_click(cx.listener(|this, _, window, cx| {
                this.assistant.talk.take_answer_back();
                this.scroll(SCROLL).set_offset(Point::default());
                this.focus_assistant(window, cx);
                cx.notify();
            }))
        });
        let head = div()
            .flex()
            .gap(px(8.))
            .px(px(8.))
            .pb(px(4.))
            .child(div().flex_1().min_w_0().child(question.asks.clone()))
            .children(back)
            .children(place);
        let rows = question.choices.iter().enumerate();
        let rows: Vec<_> = rows.map(|(row, choice)| self.choice_row(at, row, choice, cx)).collect();
        let body = div()
            .w_full()
            .px(px(4.))
            .pt(px(8.))
            .pb(px(4.))
            .child(head)
            .children(rows);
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
            .border_color(theme.line);
        Some(
            card.child(follows(page, &scroll, body))
                .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll))),
        )
    }

    fn choice_row(
        &self,
        question: usize,
        row: usize,
        choice: &Choice,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let answer = choice.name.clone();
        let first = (row == 0).then(|| grey("Recommended", theme).flex_none().text_size(px(12.)));
        let name = div()
            .flex()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().child(choice.name.clone()));
        let why = (!choice.why.is_empty()).then(|| grey(choice.why.clone(), theme).text_size(px(12.)));
        press(("choice", question * 10 + row), choice.name.clone(), theme)
            .w_full()
            .px(px(8.))
            .py(px(4.))
            .whitespace_normal()
            .rounded(px(7.))
            .child(wash(theme.raised, 7.))
            .child(div().relative().w_full().child(name.children(first)).children(why))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.answer_question(answer.clone(), cx);
                // The next answer may be typed.
                this.focus_assistant(window, cx);
            }))
    }

    /// Questions in the conversation, with what the user said to each.
    pub(in crate::assistant) fn answered_questions(&self, item: &Item, questions: &Questions) -> Div {
        let theme = &self.theme;
        let is_open = item.state == State::Running;
        let lines = questions.all.iter().enumerate().filter_map(|(at, question)| {
            let answer = match questions.answers.get(at) {
                Some(answer) => div().child(answer.clone()),
                None if is_open => return None,
                None => grey("Not answered", theme),
            };
            Some(div().child(grey(question.asks.clone(), theme)).child(answer))
        });
        div().flex().flex_col().gap(px(6.)).children(lines)
    }
}
