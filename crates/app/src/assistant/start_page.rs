//! What the panel shows before the first question: how the account stands, what is sent, and something to begin with.

use gpui::{Context, Div, FontWeight, ParentElement, Styled, div, prelude::*, px};

use crate::{
    checks::Set,
    theme::Theme,
    widgets::{link, switch},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn assistant_start(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let page = div().flex().flex_col().gap(px(14.));
        if self.file.is_none() {
            return page.child(grey("No project open.", theme));
        }
        let is_private = self.assistant.is_private;
        page.when(!is_private, |s| s.child(self.account_part(cx)))
            .child(self.privacy_part(cx))
            .when(self.can_ask(), |s| s.child(self.suggestions(cx)))
    }

    /// The account the answers come from, and what to do when there is none.
    fn account_part(&self, cx: &mut Context<Self>) -> Div {
        div().child(title("Account")).child(self.account_line(cx))
    }

    fn privacy_part(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let is_private = self.assistant.is_private;
        let name = "Keep this project private";
        let words = match is_private {
            true => {
                "Nothing of this project is sent. This is saved in the project, so it holds for everyone who opens it."
            }
            false => {
                "What the assistant reads of this design goes to Anthropic, under your own account. Nothing is sent \
                 before your first question."
            }
        };
        let switch = switch("private", name, is_private, theme)
            .on_click(cx.listener(move |this, _, _, cx| this.keep_private(!is_private, cx)));
        div()
            .child(title("What is sent"))
            .child(grey(words, theme))
            .child(line().child(div().flex_1().child(name)).child(switch))
    }

    /// Questions that suit the design as it stands.
    fn suggestions(&self, cx: &mut Context<Self>) -> Div {
        let errors = |set: Set| self.checks.of(set).findings.as_ref().map_or(0, |found| found.errors);
        let mut all = vec!["What does this circuit do?".to_owned()];
        if errors(Set::Board) + errors(Set::Schematic) > 0 {
            all.push("Which errors should I look at first?".to_owned());
        }
        if self.design.has_board {
            let is_set_up = self.simulation.loaded(&self.design).is_some();
            all.push(match is_set_up {
                true => "Where is most of the voltage lost?".to_owned(),
                false => "What do I have to set up to simulate voltage drop?".to_owned(),
            });
            all.push("Is the decoupling close enough?".to_owned());
        }
        let theme = &self.theme;
        let lines = all.into_iter().enumerate().map(|(at, words)| {
            let asked = words.clone();
            link(("suggested", at), words, theme)
                .py(px(4.))
                .on_click(cx.listener(move |this, _, _, cx| this.ask_words(asked.clone(), cx)))
        });
        div()
            .child(title("To begin with"))
            .child(div().flex().flex_col().items_start().children(lines))
    }
}

pub(super) fn grey(words: impl Into<gpui::SharedString>, theme: &Theme) -> Div {
    div().text_color(theme.ink3).child(words.into())
}

fn title(words: &'static str) -> Div {
    div().h(px(24.)).font_weight(FontWeight::SEMIBOLD).child(words)
}

pub(super) fn line() -> Div {
    div().flex().items_center().gap(px(8.)).min_h(px(30.))
}
