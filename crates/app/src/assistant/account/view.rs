//! How the account is shown: its state, what is wrong with it, and the button that mends it.

use ecad_assist::Standing;
use gpui::{ClipboardItem, Context, Div, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use super::{Account, SigningIn};
use crate::{
    assistant::start::{grey, line},
    widgets::{button, icon, icons, main_button},
    workspace::Workspace,
};

/// Where Claude Code is to be had.
const INSTALL: &str = "https://code.claude.com/docs/en/setup";

/// Something the assistant can't do without.
struct Need {
    name: &'static str,
    /// `None` if it isn't known.
    is_met: Option<bool>,
    state: SharedString,
}

impl Workspace {
    /// One line with the state or the button, and under it what there is to say about it.
    pub(in crate::assistant) fn account_line(&self, cx: &mut Context<Self>) -> Div {
        let row = line()
            .child("Claude Code")
            .child(div().flex_1())
            .child(grey(state(&self.assistant.account), &self.theme))
            .children(self.account_act(cx));
        div().child(row).children(self.account_words(cx))
    }

    /// Everything that is needed, a line for each, with the button on the one that is missing. While the assistant is
    /// off there are no buttons, as nothing is to be done yet.
    pub(in crate::assistant) fn account_steps(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let is_on = self.settings.assistant;
        let mut rows = div();
        for need in needs(&self.assistant.account) {
            let (picture, colour) = match need.is_met {
                Some(true) => (icon(icons::TICK), theme.ok),
                Some(false) => (icon(icons::CLOSE), theme.warn),
                None => (icon(icons::DOTS), theme.ink3),
            };
            let act = (need.is_met == Some(false) && is_on)
                .then(|| self.account_act(cx))
                .flatten();
            let state = act.is_none().then(|| grey(need.state, theme));
            let row = line()
                .child(div().flex_none().text_color(colour).child(picture.size(px(14.))))
                .child(div().flex_1().child(need.name))
                .children(state)
                .children(act);
            rows = rows.child(row);
        }
        rows.when(is_on, |s| s.children(self.account_words(cx)))
    }

    /// What there is to say, and what else can be done.
    fn account_words(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let account = &self.assistant.account;
        let words = match &self.assistant.not_mended {
            Some(why) if account.program().is_none() => div().text_color(theme.err).child(why.clone()),
            _ => grey(in_words(account)?, theme),
        };
        let more = match account {
            Account::Stands(Standing::Missing | Standing::Unsure(..)) => {
                let again = button("lookagain", "Check again", theme);
                vec![again.on_click(cx.listener(|this, _, _, cx| this.look_for_account(true, cx)))]
            }
            Account::SigningIn(signing_in) => signing_in
                .link
                .iter()
                .flat_map(|link| self.link_buttons(link, cx))
                .collect(),
            _ => vec![],
        };
        let more = (!more.is_empty()).then(|| line().children(more));
        Some(div().child(words.py(px(4.))).children(more))
    }

    /// For another browser than the usual one, or a page that was closed.
    fn link_buttons(&self, link: &str, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        let (opened, copied) = (link.to_owned(), link.to_owned());
        let open = button("opensignin", "Open again", &self.theme);
        let copy = button("copysignin", "Copy link", &self.theme);
        [
            open.on_click(move |_, _, cx| cx.open_url(&opened)),
            copy.on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                this.flash("Copied the link.", cx);
            })),
        ]
    }

    /// The button for what is missing.
    fn account_act(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        match &self.assistant.account {
            Account::Stands(Standing::Missing) => {
                let get = main_button("getclaude", "Get Claude Code", theme);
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
            Account::SigningIn(_) => {
                let stop = button("stopsignin", "Cancel", theme);
                Some(stop.on_click(cx.listener(|this, _, _, cx| this.give_up_signing_in(cx))))
            }
            _ => None,
        }
    }
}

impl Account {
    /// What has to be done before something can be asked. `None` if nothing has.
    pub(in crate::assistant) fn before_asking(&self) -> Option<&'static str> {
        Some(match self {
            Self::Unknown | Self::Looking { .. } => "Looking for Claude Code…",
            Self::Updating { .. } => "Updating Claude Code…",
            Self::SigningIn(_) | Self::Stands(Standing::SignedOut(_)) => "Sign in first",
            Self::Stands(Standing::Missing) => "Needs Claude Code",
            Self::Stands(Standing::TooOld { .. }) => "Update Claude Code first",
            Self::Stands(Standing::SignedIn(_) | Standing::Unsure(..)) => return None,
        })
    }
}

/// The state, if there is no button in its place.
fn state(account: &Account) -> &'static str {
    match account {
        Account::Unknown | Account::Looking { .. } => "Looking…",
        Account::Updating { .. } => "Updating…",
        Account::Stands(Standing::SignedIn(_)) => "Signed in",
        Account::Stands(Standing::Unsure(..)) => "Couldn't check",
        Account::Stands(_) | Account::SigningIn(_) => "",
    }
}

fn needs(account: &Account) -> [Need; 3] {
    let need = |name, is_met, state: &str| Need {
        name,
        is_met,
        state: state.to_owned().into(),
    };
    let program = |is_met, state: &str| need("Claude Code", is_met, state);
    let version = |is_met, state: &str| need("Version", is_met, state);
    let user = |is_met, state: &str| need("Claude account", is_met, state);
    let (yes, no) = (Some(true), Some(false));
    let (there, new) = (program(yes, "Installed"), version(yes, "New enough"));
    match account {
        Account::Unknown | Account::Looking { .. } => [program(None, "Looking…"), version(None, ""), user(None, "")],
        Account::Updating { .. } => [there, version(no, "Updating…"), user(None, "")],
        Account::SigningIn(_) => [there, new, user(no, "Signing in…")],
        Account::Stands(standing) => match standing {
            Standing::Missing => [program(no, "Not installed"), version(None, ""), user(None, "")],
            Standing::TooOld { has, .. } => [there, version(no, &format!("{has}, too old")), user(None, "")],
            Standing::SignedOut(_) => [there, new, user(no, "Signed out")],
            Standing::Unsure(..) => [there, version(None, "Couldn't check"), user(None, "Couldn't check")],
            Standing::SignedIn(_) => [there, new, user(yes, "Signed in")],
        },
    }
}

fn in_words(account: &Account) -> Option<SharedString> {
    let words = match account {
        Account::SigningIn(SigningIn { link: Some(_), .. }) => {
            "Sign in on the page in your browser. The panel goes on by itself.".into()
        }
        Account::SigningIn(_) => "Your browser is opening.".into(),
        Account::Stands(Standing::Missing) => {
            "The assistant runs on Claude Code, with your own Claude account. It isn't installed on this computer."
                .into()
        }
        Account::Stands(Standing::TooOld { has, needs, .. }) => {
            format!("Version {has} is too old. The assistant needs {needs} or newer.").into()
        }
        Account::Stands(Standing::SignedOut(_)) => "You aren't signed in. That's done in your browser.".into(),
        Account::Stands(Standing::Unsure(_, why)) => {
            format!("{why} You can ask anyway, and it says so if you have to sign in.").into()
        }
        _ => return None,
    };
    Some(words)
}
