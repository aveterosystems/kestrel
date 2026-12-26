//! The conversation as it is drawn: questions, what was looked up for them, and answers.

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement, StyledText,
    Window, div, prelude::*, px,
};

use super::{Account, Said, start_page::grey, tools::Step, words::Block, words::Words};
use crate::{
    checks::Set,
    widgets::{icon, icons, press, turning, wash},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn conversation(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(12.)).pt(px(2.));
        let mut steps: Vec<AnyElement> = vec![];
        let together = |steps: &mut Vec<AnyElement>| {
            let lines = std::mem::take(steps);
            (!lines.is_empty()).then(|| div().flex().flex_col().children(lines))
        };
        for (at, said) in self.assistant.talk.iter().enumerate() {
            if let Said::Step(step) = said {
                steps.push(self.told_step(step, window, cx));
                continue;
            }
            body = body.children(together(&mut steps)).child(match said {
                Said::You { words, about } => self.question(words, about.as_deref()),
                Said::Answer(words) => self.answer(at, words, cx),
                Said::Note(words) => div().text_color(self.theme.err).child(words.clone()),
                Said::Step(_) => div(),
            });
        }
        body = body.children(together(&mut steps));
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
