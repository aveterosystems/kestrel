//! A step or a thought in one line, which opens to all of it: what a tool was given and what it answered, or the thought
//! in full.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::{
    Item, State, What,
    step_icon::step_icon,
    thought::{headline, latest, under_title},
};
use crate::{
    acting::with_so_far,
    assistant::{start::grey, tools::Exchange},
    checks::Set,
    panels::section::caret,
    widgets::{EASE, arriving, eased, icon, icons, link, press, scrolling_box, shimmering, unfolding, wash},
    workspace::Workspace,
};

/// How high a line of the work is.
pub(super) const LINE: f32 = 26.;
/// How far what is under a line is set in, which is where its words begin.
const INSET: f32 = 21.;
/// How high an opened step gets before it scrolls.
const HIGHEST: f32 = 260.;
/// How high a line of what is being thought is, and how many of them are shown.
const THOUGHT_LINE: f32 = 17.5;
const THOUGHT_LINES: f32 = 4.;

/// A step or a thought as its line shows it.
struct Line {
    picture: &'static str,
    words: String,
    /// What it came to.
    end: String,
    is_openable: bool,
}

impl Workspace {
    /// `is_new` has it come in with a movement when it is first drawn.
    pub(super) fn step(&self, item: &Item, is_new: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(line) = line(item) else {
            return div().into_any_element();
        };
        let is_open = line.is_openable && self.assistant.open_steps.contains(&item.id);
        let head = self.told_step(item, line, is_open, window, cx);
        let inside = unfolding(&format!("step {}", item.id), is_open, window, cx, |window, cx| {
            self.step_in_full(item, window, cx)
        });
        let latest = self.latest_thought(item, is_open, window, cx);
        let all = div().flex().flex_col().child(head).children(latest).children(inside);
        match is_new {
            true => arriving(&format!("step {}", item.id), all, window, cx).into_any_element(),
            false => all.into_any_element(),
        }
    }

    fn told_step(
        &self,
        item: &Item,
        line: Line,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let id = item.id;
        let is_live = item.state == State::Running;
        let spoken = line.words.clone();
        let words = match is_live {
            true => shimmering(line.words, theme, window, cx).into_any_element(),
            false => line.words.into_any_element(),
        };
        let turn = SharedString::from(format!("turn step {id}"));
        let caret = line.is_openable.then(|| {
            let caret = caret(turn.into(), !is_open, "step", theme, window, cx);
            // Only the line under the pointer has one, as there are many of them.
            let is_quiet = !is_open;
            let caret = div().relative().flex_none().child(caret);
            caret.when(is_quiet, |s| s.opacity(0.).group_hover("step", |s| s.opacity(1.)))
        });
        let row = press(("step", id), spoken, theme)
            .group("step")
            .w_full()
            .min_h(px(LINE))
            .gap(px(7.))
            .rounded(px(6.))
            .text_color(theme.ink2)
            .when(line.is_openable, |s| {
                s.child(wash(theme.raised, 6.)).aria_expanded(is_open)
            })
            .child(self.step_mark(item, line.picture, window, cx))
            .child(div().relative().flex_1().min_w_0().truncate().child(words))
            .child(div().relative().flex_none().text_color(theme.ink3).child(line.end))
            .children(caret);
        match line.is_openable {
            false => row.cursor_default().into_any_element(),
            true => row
                .on_click(cx.listener(move |this, _, _, cx| {
                    let open = &mut this.assistant.open_steps;
                    if !open.remove(&id) {
                        open.insert(id);
                    }
                    cx.notify();
                }))
                .into_any_element(),
        }
    }

    /// Its icon, gold while it is under way. The colour goes over to how it ended.
    fn step_mark(&self, item: &Item, picture: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let is_over = f32::from(u8::from(item.state != State::Running));
        let key = SharedString::from(format!("over {}", item.id));
        let over = eased(key, is_over, 400, EASE, window, cx);
        let end = match item.state {
            // Agents often fail a step and recover, so it is no alarm.
            State::Failed => theme.ink3.blend(theme.err.opacity(0.7)),
            _ => theme.ink3,
        };
        div()
            .relative()
            .flex_none()
            .text_color(theme.gold.blend(end.opacity(over)))
            .child(icon(picture).size(px(14.)))
    }

    fn step_in_full(&self, item: &Item, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let page = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(10.))
            .py(px(8.))
            .text_size(px(12.));
        let page = page.text_color(theme.ink2);
        let page = match &item.what {
            What::Thought(text) => {
                let text = self
                    .text(item.id, under_title(&text.words.blocks), cx)
                    .pl(px(INSET))
                    .pb(px(6.));
                return text.text_color(theme.ink2).into_any_element();
            }
            What::Step(step) => {
                let page = page.children(self.exchanged(&step.exchange));
                let table = step.checked.filter(|_| item.state == State::Done);
                page.children(table.map(|set| self.way_to_the_table(item.id, set, cx)))
            }
            What::PastStep(past) => page.children(self.exchanged(&past.exchange)),
            _ => page,
        };
        let name = SharedString::from(format!("in full {}", item.id));
        let page = scrolling_box(name, px(HIGHEST), page, window, cx);
        let frame = page
            .ml(px(INSET))
            .mt(px(2.))
            .mb(px(6.))
            .rounded(px(8.))
            .bg(theme.raised);
        div().child(frame).into_any_element()
    }

    /// The last sentences of a thought under its line, for as long as it goes on.
    fn latest_thought(
        &self,
        item: &Item,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let What::Thought(text) = &item.what else {
            return None;
        };
        let words = latest(&text.text);
        let is_live = item.state == State::Running && !is_open && !words.is_empty();
        let ink = self.theme.ink2;
        unfolding(&format!("latest {}", item.id), is_live, window, cx, |_, _| {
            // It stands on its last line, so the newest words are the ones that show.
            let shown = div()
                .max_h(px(THOUGHT_LINE * THOUGHT_LINES))
                .overflow_hidden()
                .flex()
                .flex_col()
                .justify_end()
                .line_height(px(THOUGHT_LINE))
                .text_color(ink)
                .child(div().flex_none().child(words));
            div().pl(px(INSET)).pb(px(4.)).child(shown).into_any_element()
        })
    }

    fn exchanged(&self, exchange: &Exchange) -> Vec<Div> {
        let parts = [("Given", &exchange.given), ("Answer", &exchange.answered)];
        let parts = parts.into_iter().filter(|(_, words)| !words.is_empty());
        let part = |(title, words): (&'static str, &SharedString)| {
            let words = div().min_w_0().child(words.clone());
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(grey(title, &self.theme))
                .child(words)
        };
        parts.map(part).collect()
    }

    /// The checks have a table that shows the same, and more.
    fn way_to_the_table(&self, id: u64, set: Set, cx: &mut Context<Self>) -> impl IntoElement {
        let button = link(("table", id), "Show in the table", &self.theme);
        let button =
            button.on_click(cx.listener(move |this, _, window, cx| this.show_table(Set::tab(set), window, cx)));
        div().flex().child(button)
    }
}

/// `None` for what is no step.
fn line(item: &Item) -> Option<Line> {
    let ended = |figure: &str| match item.state {
        State::Stopped => "Stopped".to_owned(),
        State::Failed => String::new(),
        _ => figure.to_owned(),
    };
    Some(match &item.what {
        What::Step(step) => {
            let words = step.told(item.state);
            let is_live = item.state == State::Running;
            Line {
                picture: step_icon(&step.exchange.tool),
                words: match is_live && !step.figure.is_empty() {
                    true => with_so_far(&words, &step.figure),
                    false => words,
                },
                end: if is_live { String::new() } else { ended(&step.figure) },
                is_openable: !step.exchange.is_empty() || step.checked.is_some(),
            }
        }
        What::PastStep(past) => Line {
            picture: step_icon(&past.exchange.tool),
            words: past.words.clone(),
            end: ended(&past.figure),
            is_openable: !past.exchange.is_empty(),
        },
        What::Thought(text) => Line {
            picture: icons::THOUGHT,
            words: headline(&text.text).unwrap_or_else(|| "Thinking".to_owned()),
            end: String::new(),
            is_openable: !text.text.trim().is_empty(),
        },
        _ => return None,
    })
}
