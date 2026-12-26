//! What the panel shows before the first question: how the account stands, what is sent, and something to begin with.

use gpui::{Context, Div, FontWeight, ParentElement, Styled, div, prelude::*, px};

use super::Account;
use crate::{
    checks::Set,
    theme::Theme,
    widgets::{button, link, main_button, switch},
    workspace::Workspace,
};

/// Where Claude Code is to be had.
const INSTALL: &str = "https://code.claude.com/docs/en/setup";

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
    pub(super) fn account_part(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let part = div().child(title("Account"));
        let (state, act, words) = match &self.assistant.account {
            Account::Unknown | Account::Looking { .. } => ("Looking…", None, None),
            Account::SignedIn(_) => ("Signed in", None, None),
            Account::Missing => {
                let get = button("getclaude", "Get Claude Code", theme)
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(INSTALL)));
                let words = "The assistant runs on Claude Code, with your own Claude account. It isn't installed on this \
                             computer.";
                ("", Some(get), Some(words.to_owned()))
            }
            Account::SignedOut(program) => {
                let program = program.clone();
                let sign_in = main_button("signin", "Sign in", theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.sign_in_to_assistant(program.clone(), cx)));
                (
                    "",
                    Some(sign_in),
                    Some("Claude Code opens your browser to sign in.".to_owned()),
                )
            }
            Account::SigningIn { .. } => {
                let stop = button("stopsignin", "Cancel", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.give_up_signing_in(cx)));
                ("", Some(stop), Some("Finish signing in in your browser.".to_owned()))
            }
            Account::Failed(why) => ("", None, Some(why.clone())),
        };
        let is_ready = matches!(self.assistant.account, Account::SignedIn(_) | Account::Looking { .. });
        let again = button("lookagain", "Check again", theme).on_click(cx.listener(|this, _, _, cx| {
            this.look_for_account(cx);
            cx.notify();
        }));
        let can_retry = matches!(self.assistant.account, Account::Missing | Account::Failed(_));
        let row = line()
            .child("Claude")
            .child(div().flex_1())
            .child(grey(state, theme))
            .children(act);
        part.child(row)
            .children(words.filter(|_| !is_ready).map(|words| grey(words, theme).py(px(4.))))
            .when(can_retry, |s| s.child(line().child(again)))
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
            all.push("Which decoupling capacitors are far from their pins?".to_owned());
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

fn line() -> Div {
    div().flex().items_center().gap(px(8.)).min_h(px(30.))
}
