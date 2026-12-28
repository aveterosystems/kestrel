//! Drawing the rows of the conversation.

use gpui::{
    AnyElement, Context, Div, Hsla, IntoElement, ParentElement, ScrollEvent, SharedString, Styled, Window, div,
    prelude::*, px,
};

use super::{
    Answerer, Item, Message, State, What,
    answerer::signature,
    following::is_near,
    rows::{Live, Row, lasted, rows},
};
use crate::{
    acting::with_so_far,
    assistant::start::grey,
    checks::Set,
    panels::section::{caret, scroller},
    widgets::{floating, icon, icons, link, press, turned, wash},
    workspace::Workspace,
};
use ecad_assist::{Kind, Phase};

/// Above and below the conversation, in points.
const EDGE: (f32, f32) = (4., 14.);
/// How high a line of the work is.
const LINE: f32 = 23.;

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
            Row::Working { id, by, time } => {
                let clock = self.clock(format!("Working for {}", lasted(*time)));
                self.signed(*id, *by, clock).into_any_element()
            }
            Row::Live(live) => self.live(live).into_any_element(),
            Row::Fold {
                id,
                by,
                words,
                is_open,
                work,
            } => {
                let items = work.iter().map(|item| self.item(item, cx)).collect::<Vec<_>>();
                let line = self.signed(*id, *by, self.fold(*id, words, *is_open, window, cx));
                let all = div().flex().flex_col().gap(px(2.)).child(line);
                all.children(items).into_any_element()
            }
            Row::Item(item) => match &item.what {
                What::Plan(plan) => self.plan_card(plan, window, cx).into_any_element(),
                _ => self.item(item, cx),
            },
        }
    }

    fn item(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        match &item.what {
            What::Answer(text) => self.text(item.id, &text.words, cx).into_any_element(),
            What::Thought(text) => self
                .text(item.id, &text.words, cx)
                .pl(px(21.))
                .py(px(2.))
                .text_color(theme.ink3)
                .into_any_element(),
            What::Step(step) => {
                let table = step.checked.filter(|_| item.state == State::Done);
                self.told_step(item, step.told(item.state), &step.figure, table, cx)
            }
            What::PastStep { words, figure } => self.told_step(item, words.clone(), figure, None, cx),
            What::PastFailure(words) => div().text_color(theme.err).child(words.clone()).into_any_element(),
            What::Questions(questions) => self.answered_questions(item, questions).into_any_element(),
            // It is no part of the work that folds.
            What::Plan(_) => div().into_any_element(),
            What::Notice(words) => grey(words.clone(), theme).into_any_element(),
            What::Failure(kind, why) => self.failure(item, *kind, why, cx).into_any_element(),
            What::Message(message) => self.message(item, message, cx).into_any_element(),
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

    /// A line about the work on the message `id`, after who does it.
    fn signed(&self, id: u64, by: Option<&Answerer>, line: impl IntoElement) -> Div {
        let by = by.map(|by| signature(("by", id), by, &self.theme));
        let line = div().flex_none().child(line);
        div().flex().items_center().gap(px(8.)).children(by).child(line)
    }

    /// As high while it works as when it has folded, so that the answer stays where it is.
    fn clock(&self, words: String) -> Div {
        grey(words, &self.theme).min_h(px(LINE)).flex().items_center()
    }

    /// What it is doing now. Nothing turns or blinks: the seconds above it show that it is alive.
    fn live(&self, live: &Live) -> Div {
        let theme = &self.theme;
        let words = match live {
            Live::Stopping => "Stopping…".to_owned(),
            Live::Step(step, State::Running) if !step.figure.is_empty() => {
                with_so_far(&step.told(State::Running), &step.figure)
            }
            Live::Step(step, state) => step.told(*state),
            Live::Asking => "Waiting for you".to_owned(),
            Live::Thought(words) | Live::Preparing(words) => words.clone(),
            Live::Writing => "Writing".to_owned(),
            Live::Phase(phase) => phase_in_words(self.assistant.talk.asked.kind, *phase),
        };
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_h(px(LINE))
            .child(
                div()
                    .flex_none()
                    .size(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dot(theme.gold)),
            )
            .child(div().flex_1().min_w_0().truncate().child(words))
    }

    /// The work that is over, in one line that opens to all of it.
    fn fold(
        &self,
        id: u64,
        words: &str,
        is_open: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(is_open) = is_open else {
            return self.clock(words.to_owned()).into_any_element();
        };
        let turn = SharedString::from(format!("turn {id}"));
        let caret = caret(turn.into(), !is_open, "work", &self.theme, window, cx);
        press(("work", id), words.to_owned(), &self.theme)
            .group("work")
            .aria_expanded(is_open)
            .self_start()
            .min_h(px(LINE))
            .gap(px(4.))
            .text_color(self.theme.ink3)
            .child(words.to_owned())
            .child(caret)
            .on_click(cx.listener(move |this, _, _, cx| {
                let open = &mut this.assistant.open_work;
                if !open.remove(&id) {
                    open.insert(id);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// One line for what was looked up. That of the checks opens their table.
    fn told_step(
        &self,
        item: &Item,
        words: String,
        figure: &str,
        table: Option<Set>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let (picture, end) = match item.state {
            State::Failed => (icons::CLOSE, String::new()),
            State::Stopped => (icons::STOP, "Stopped".to_owned()),
            _ => (icons::TICK, figure.to_owned()),
        };
        let line = press(("step", item.id), words.clone(), theme)
            .w_full()
            .min_h(px(LINE))
            .gap(px(7.))
            .rounded(px(6.))
            .text_color(theme.ink3)
            .when(table.is_some(), |s| s.child(wash(theme.raised, 6.)))
            .child(icon(picture).size(px(14.)))
            .child(div().relative().flex_1().min_w_0().truncate().child(words))
            .child(div().relative().flex_none().child(end));
        match table {
            None => line.cursor_default().into_any_element(),
            Some(set) => line
                .on_click(cx.listener(move |this, _, window, cx| this.show_table(Set::tab(set), window, cx)))
                .into_any_element(),
        }
    }
}

/// Marks what is being done.
pub(super) fn dot(colour: Hsla) -> Div {
    div().size(px(6.)).rounded(px(3.)).bg(colour)
}

fn phase_in_words(kind: Kind, phase: Phase) -> String {
    match phase {
        Phase::Starting => format!("Starting {}", kind.name()),
        Phase::Asked => format!("Waiting for {}", kind.model()),
        Phase::Thinking => "Thinking".to_owned(),
        Phase::Offline => "No connection. Trying again".to_owned(),
        Phase::Busy => format!("{} is busy. Trying again", kind.model()),
    }
}
