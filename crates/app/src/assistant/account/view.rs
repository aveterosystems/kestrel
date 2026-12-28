//! How the account is shown: its state, what is wrong with it, and the button that mends it.

use ecad_assist::{Kind, Standing};
use gpui::{ClipboardItem, Context, Div, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use super::{Account, SigningIn};
use crate::{
    assistant::start::{grey, line},
    widgets::{button, icon, icons, main_button},
    workspace::Workspace,
};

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
            .child(self.agent_kind().name())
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
        for need in needs(self.agent_kind(), &self.assistant.account) {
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
        let out = self.sign_out_button(cx).filter(|_| is_on);
        let rows = rows.children(out.map(|out| line().child(div().flex_1()).child(out)));
        rows.when(is_on, |s| s.children(self.account_words(cx)))
    }

    /// What there is to say, and what else can be done.
    fn account_words(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let account = &self.assistant.account;
        let words = match &self.assistant.not_mended {
            Some(why) if account.program().is_none() => div().text_color(theme.err).child(why.clone()),
            _ => grey(in_words(self.agent_kind(), account)?, theme),
        };
        let more = match account {
            Account::Stands(Standing::Missing) => {
                let page = self.agent_kind().install_page();
                let own = button("installpage", "Install it yourself", theme);
                vec![own.on_click(move |_, _, cx| cx.open_url(page)), self.look_again(cx)]
            }
            Account::Stands(Standing::Unsure(..)) => vec![self.look_again(cx)],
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

    fn look_again(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let again = button("lookagain", "Check again", &self.theme);
        again.on_click(cx.listener(|this, _, _, cx| this.look_for_account(true, cx)))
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

    /// Only for a login that the agent has here and nowhere else. Another would be gone from the user's terminal as well.
    fn sign_out_button(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let Account::Stands(Standing::SignedIn(program)) = &self.assistant.account else {
            return None;
        };
        let program = program.clone();
        let out = button("signout", "Sign out", &self.theme);
        let out = out.on_click(cx.listener(move |this, _, _, cx| this.sign_out_of_assistant(program.clone(), cx)));
        self.agent_kind().has_own_login().then_some(out)
    }

    /// The button for what is missing.
    fn account_act(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        match &self.assistant.account {
            Account::Stands(Standing::Missing) => {
                let set_up = main_button("installagent", "Set up", theme);
                Some(set_up.on_click(cx.listener(|this, _, _, cx| this.install_agent(cx))))
            }
            Account::Stands(Standing::TooOld { program, .. }) => {
                let program = program.clone();
                let update = main_button("updateagent", "Update", theme);
                Some(update.on_click(cx.listener(move |this, _, _, cx| this.update_agent(program.clone(), cx))))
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
    pub(in crate::assistant) fn before_asking(&self, kind: Kind) -> Option<String> {
        let name = kind.name();
        Some(match self {
            Self::Unknown | Self::Looking { .. } => format!("Looking for {name}…"),
            Self::Installing { .. } => format!("Installing {name}…"),
            Self::Updating { .. } => format!("Updating {name}…"),
            Self::SigningIn(_) | Self::Stands(Standing::SignedOut(_)) => "Sign in first".to_owned(),
            Self::Stands(Standing::Missing) => format!("Needs {name}"),
            Self::Stands(Standing::TooOld { .. }) => format!("Update {name} first"),
            Self::Stands(Standing::SignedIn(_) | Standing::Unsure(..)) => return None,
        })
    }
}

/// The state, if there is no button in its place.
fn state(account: &Account) -> &'static str {
    match account {
        Account::Unknown | Account::Looking { .. } => "Looking…",
        Account::Installing { .. } => "Installing…",
        Account::Updating { .. } => "Updating…",
        Account::Stands(Standing::SignedIn(_)) => "Signed in",
        Account::Stands(Standing::Unsure(..)) => "Couldn't check",
        Account::Stands(_) | Account::SigningIn(_) => "",
    }
}

fn needs(kind: Kind, account: &Account) -> [Need; 3] {
    let need = |name, is_met, state: &str| Need {
        name,
        is_met,
        state: state.to_owned().into(),
    };
    let program = |is_met, state: &str| need(kind.name(), is_met, state);
    let version = |is_met, state: &str| need("Version", is_met, state);
    let user = |is_met, state: &str| need(kind.account(), is_met, state);
    let (yes, no) = (Some(true), Some(false));
    let (there, new) = (program(yes, "Installed"), version(yes, "New enough"));
    match account {
        Account::Unknown | Account::Looking { .. } => [program(None, "Looking…"), version(None, ""), user(None, "")],
        Account::Installing { .. } => [program(None, "Installing…"), version(None, ""), user(None, "")],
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

fn in_words(kind: Kind, account: &Account) -> Option<SharedString> {
    let words = match account {
        Account::SigningIn(SigningIn { link: Some(_), .. }) => {
            "Sign in on the page in your browser. It goes on here by itself.".into()
        }
        Account::SigningIn(_) => "Your browser is opening. Sign in there, and it goes on here by itself.".into(),
        Account::Stands(Standing::Missing) => {
            let (name, own, company) = (kind.name(), kind.account(), kind.company());
            format!(
                "The assistant runs on {company}'s {name}, with your own {own}. Set up installs it with {company}'s \
                 installer, and then you sign in in your browser."
            )
            .into()
        }
        Account::Installing { .. } => {
            let company = kind.company();
            format!("It's downloaded from {company}, which can take a few minutes. Then your browser opens to sign in.")
                .into()
        }
        Account::Stands(Standing::TooOld { has, needs, .. }) => {
            format!("Version {has} is too old. The assistant needs {needs} or newer.").into()
        }
        Account::Stands(Standing::SignedOut(_)) if kind.has_own_login() => {
            let name = kind.name();
            format!("You aren't signed in. That's done in your browser, apart from your own use of {name}.").into()
        }
        Account::Stands(Standing::SignedOut(_)) => "You aren't signed in. That's done in your browser.".into(),
        Account::Stands(Standing::Unsure(_, why)) => {
            format!("{why} You can ask anyway, and it says so if you have to sign in.").into()
        }
        _ => return None,
    };
    Some(words)
}
