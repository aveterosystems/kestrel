//! The conversation as it is drawn: questions, what was looked up for them, and answers.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement, SharedString,
    StyledText, Window, div, prelude::*, px,
};

use super::{Account, Said, start_page::grey, tools::Step, words::Block, words::Words};
use crate::{
    checks::Set,
    panels::section::caret,
    widgets::{icon, icons, press, turning, wash},
    workspace::{Selection, Workspace},
};

/// How many from the first on are work on the way to an answer: steps, and what was said between them.
fn work(talk: &[Said]) -> usize {
    let is_step = |said: Option<&Said>| matches!(said, Some(Said::Step(_)));
    let is_work = |at: &usize| match &talk[*at] {
        Said::Step(_) => true,
        Said::Answer(_) => is_step(talk.get(at + 1)),
        _ => false,
    };
    (0..talk.len()).take_while(is_work).count()
}

/// So many steps stay on show under an answer.
const FEW: usize = 4;

impl Workspace {
    pub(super) fn conversation(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(12.)).pt(px(2.));
        let talk = &self.assistant.talk;
        let mut at = 0;
        while let Some(said) = talk.get(at) {
            let end = at + work(&talk[at..]);
            body = body.child(match said {
                _ if end > at => self.looked_up(at..end, window, cx),
                Said::You { words, about } => self.question(words, about.as_deref()),
                Said::Answer(words) => self.answer(at, words, cx),
                Said::Note(words) => div().text_color(self.theme.err).child(words.clone()),
                Said::Stopped | Said::Step(_) => grey("Stopped", &self.theme),
            });
            at = end.max(at + 1);
        }
        let is_in = matches!(self.assistant.account, Account::SignedIn(_));
        body.when(self.assistant.is_busy && !self.shows_work(), |s| {
            s.child(self.working("Thinking", window, cx))
        })
        .when(!is_in, |s| s.child(self.account_part(cx)))
    }

    /// Whether something in the conversation shows already that it is at work.
    fn shows_work(&self) -> bool {
        match self.assistant.talk.last() {
            Some(Said::Step(step)) => !step.is_done,
            Some(Said::Answer(_)) => true,
            _ => false,
        }
    }

    fn question(&self, words: &str, about: Option<&str>) -> Div {
        let theme = &self.theme;
        let chip = |name: &str| {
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
                .child(crate::widgets::marked(name.to_owned()))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .bg(theme.raised)
            .children(about.map(chip))
            .child(div().child(words.to_owned()))
    }

    fn working(&self, words: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_h(px(23.))
            .child(turning(&self.theme, window, cx))
            .child(div().flex_1().min_w_0().truncate().child(words.to_owned()))
    }

    /// What was looked up. Many of them fold to one line once the answer goes on, to keep it near its question.
    fn looked_up(&self, run: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let first = run.start;
        let is_last = run.end == self.assistant.talk.len();
        let run = &self.assistant.talk[run];
        let count = run.iter().filter(|said| matches!(said, Said::Step(_))).count();
        let folds = count > FEW && !is_last;
        let is_open = !folds || self.assistant.open_steps.contains(&first);
        let mut all = div().flex().flex_col().text_color(self.theme.ink3);
        if folds {
            all = all.child(self.fold_of_steps(first, count, is_open, window, cx));
        }
        for (i, said) in run.iter().enumerate().filter(|_| is_open) {
            all = match said {
                Said::Step(step) => all.child(self.told_step(step, window, cx)),
                Said::Answer(words) => all.child(self.answer(first + i, words, cx).py(px(4.))),
                _ => all,
            };
        }
        all
    }

    fn fold_of_steps(
        &self,
        first: usize,
        count: usize,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let words = format!("Looked up {count} things");
        let turn = SharedString::from(format!("turn {first}"));
        let caret = caret(turn.into(), !is_open, "steps", &self.theme, window, cx);
        press(("steps", first), words.clone(), &self.theme)
            .group("steps")
            .aria_expanded(is_open)
            .min_h(px(23.))
            .gap(px(4.))
            .child(words)
            .child(caret)
            .on_click(cx.listener(move |this, _, _, cx| {
                let open = &mut this.assistant.open_steps;
                if !open.remove(&first) {
                    open.insert(first);
                }
                cx.notify();
            }))
    }

    /// One line for what was looked up. That of the checks opens their table.
    fn told_step(&self, step: &Step, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        if !step.is_done {
            return self.working(&step.words, window, cx).into_any_element();
        }
        let table = step.checked;
        let line = press(("step", step.id), step.words.clone(), theme)
            .w_full()
            .min_h(px(23.))
            .gap(px(7.))
            .rounded(px(6.))
            .text_color(theme.ink3)
            .when(table.is_some(), |s| s.child(wash(theme.raised, 6.)))
            .child(icon(icons::TICK).size(px(14.)))
            .child(div().relative().flex_1().min_w_0().truncate().child(step.words.clone()))
            .child(div().relative().flex_none().child(step.figure.clone()));
        match table {
            None => line.cursor_default().into_any_element(),
            Some(set) => line
                .on_click(cx.listener(move |this, _, window, cx| this.show_table(Set::tab(set), window, cx)))
                .into_any_element(),
        }
    }

    fn answer(&self, at: usize, words: &Words, cx: &mut Context<Self>) -> Div {
        let blocks = words.blocks.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(blocks.map(|(i, block)| self.block(at * 1000 + i, block, cx)))
    }

    fn block(&self, id: usize, block: &Block, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let name = HighlightStyle {
            color: Some(theme.link),
            ..Default::default()
        };
        let bold = block.bold.iter().map(|place| (place.clone(), bold));
        let names = block.names.iter().map(|place| (place.clone(), name));
        let styles = gpui::combine_highlights(bold, names);
        let text = StyledText::new(block.text.clone()).with_highlights(styles);
        let said: Vec<String> = block
            .names
            .iter()
            .map(|place| block.text[place.clone()].to_owned())
            .collect();
        let window_of = cx.weak_entity();
        let text = InteractiveText::new(("answer", id), text).on_click(block.names.clone(), move |at, _, cx| {
            // Fails only once the window has gone.
            let _ = window_of.update(cx, |this, cx| this.show_named(&said[at], cx));
        });
        let words = div().flex_1().min_w_0().child(text);
        match &block.mark {
            None => words,
            Some(mark) => div()
                .flex()
                .gap(px(6.))
                .child(grey(mark.clone(), theme).flex_none())
                .child(words),
        }
    }

    /// Selects what a name in an answer stands for, and brings it into view.
    fn show_named(&mut self, name: &str, cx: &mut Context<Self>) {
        let (facts, board) = (&self.design.facts, &self.design.board);
        let part = |name: &str| facts.part_of.get(name).copied();
        let net = || {
            let is_it = |net: &&ecad_model::NetId| *board.nets[net.0 as usize].name == *name;
            let is_short = |net: &&ecad_model::NetId| self.design.net_name(**net) == name;
            let all = &facts.net_list;
            all.iter().find(is_it).or(all.iter().find(is_short)).copied()
        };
        let part = part(name).or_else(|| part(name.rsplit_once('.')?.0));
        match (part, net()) {
            (Some(part), _) => self.select(Selection::Parts(vec![part]), false, cx),
            (None, Some(net)) => self.select(Selection::Net(net), false, cx),
            (None, None) => self.flash(format!("{name} isn't in the design any more."), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_said_between_steps_is_part_of_the_work() {
        let step = || Said::Step(Step::begun("overview", &json!({})));
        let words = || Said::Answer(Words::default());
        let you = || Said::You {
            words: String::new(),
            about: None,
        };
        assert_eq!(work(&[you(), step()]), 0);
        assert_eq!(work(&[words(), step(), step(), words(), step(), words()]), 5);
        assert_eq!(work(&[step(), you(), step()]), 1);
        assert_eq!(work(&[words(), you()]), 0);
    }
}
