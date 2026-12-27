//! How the account is shown: its state, what is wrong with it, and the button that mends it.

use ecad_assist::Standing;
use gpui::{Context, Div, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use super::Account;
use crate::{
    assistant::start_page::{grey, line},
    widgets::{button, main_button},
    workspace::Workspace,
};

/// Where Claude Code is to be had.
const INSTALL: &str = "https://code.claude.com/docs/en/setup";

/// Something to press, once it is known what that does.
type Act = Option<Stateful<Div>>;

impl Workspace {
    /// One line with the state or the button, and under it what there is to say about it.
    pub(in crate::assistant) fn account_line(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (state, words) = in_words(&self.assistant.account);
        let looks_again = matches!(
            self.assistant.account,
            Account::Stands(Standing::Missing | Standing::Unsure(..))
        );
        let again = looks_again.then(|| {
            let again = button("lookagain", "Check again", theme);
            line().child(again.on_click(cx.listener(|this, _, _, cx| this.look_for_account(true, cx))))
        });
        let row = line()
            .child("Claude Code")
            .child(div().flex_1())
            .child(grey(state, theme))
            .children(self.account_act(cx));
        let words = match &self.assistant.not_mended {
            Some(why) if self.assistant.account.program().is_none() => {
                Some(div().text_color(theme.err).child(why.clone()))
            }
            _ => (!words.is_empty()).then(|| grey(words, theme)),
        };
        div()
            .child(row)
            .children(words.map(|words| words.py(px(4.))))
            .children(again)
    }

    fn account_act(&self, cx: &mut Context<Self>) -> Act {
        let theme = &self.theme;
        match &self.assistant.account {
            Account::Stands(Standing::Missing) => {
                let get = button("getclaude", "Get Claude Code", theme);
                Some(get.on_click(cx.listener(|_, _, _, cx| cx.open_url(INSTALL))))
            }
            Account::Stands(Standing::TooOld { program, .. }) => {
                let program = program.clone();
                let update = main_button("updateclaude", "Update", theme);
                Some(update.on_click(cx.listener(move |this, _, _, cx| this.update_claude(program.clone(), cx))))
            }
            Account::Stands(Standing::SignedOut(program)) => {
                let program = program.clone();
                let sign_in = main_button("signin", "Sign in", theme);
                Some(sign_in.on_click(cx.listener(move |this, _, _, cx| {
                    this.sign_in_to_assistant(program.clone(), cx);
                })))
            }
            Account::SigningIn { .. } => {
                let stop = button("stopsignin", "Cancel", theme);
                Some(stop.on_click(cx.listener(|this, _, _, cx| this.give_up_signing_in(cx))))
            }
            _ => None,
        }
    }
}

/// The state, if there is no button in its place, and what to say about it.
fn in_words(account: &Account) -> (&'static str, SharedString) {
    match account {
        Account::Unknown | Account::Looking { .. } => ("Looking…", "".into()),
        Account::Updating { .. } => ("Updating…", "".into()),
        Account::SigningIn { .. } => ("", "Finish in your browser.".into()),
        Account::Stands(standing) => match standing {
            Standing::SignedIn(_) => ("Signed in", "".into()),
            Standing::Missing => (
                "",
                "The assistant runs on Claude Code, with your own Claude account. It isn't installed on this computer."
                    .into(),
            ),
            Standing::TooOld { has, needs, .. } => (
                "",
                format!("Version {has} is too old. The assistant needs {needs} or newer.").into(),
            ),
            Standing::SignedOut(_) => (
                "",
                "You aren't signed in. Claude Code opens your browser for it.".into(),
            ),
            Standing::Unsure(_, why) => (
                "Couldn't check",
                format!("{why} You can ask anyway, and it says so if you have to sign in.").into(),
            ),
        },
    }
}
