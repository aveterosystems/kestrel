//! Whether the agent is installed, new enough and signed in, and mending it when it isn't. Installing is done by
//! the script of its maker, and signing in and updating by the agent itself.
//!
//! - `view`: how it is shown, with the button for what is missing

mod view;

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use ecad_assist::{Kind, Standing, install, look, sign_in, sign_out, update};
use gpui::{AppContext, Context, Task};

use crate::workspace::Workspace;

/// How the user's account stands.
#[derive(Default)]
pub(super) enum Account {
    #[default]
    Unknown,
    Looking {
        _task: Task<()>,
    },
    Stands(Standing),
    /// The user signs in next, without another click.
    Installing {
        _task: Task<()>,
    },
    Updating {
        _task: Task<()>,
    },
    SigningIn(SigningIn),
}

/// On its way in the browser. It is given up when this goes.
pub(super) struct SigningIn {
    /// The page to do it on, once it is known.
    link: Option<String>,
    given_up: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for SigningIn {
    fn drop(&mut self) {
        self.given_up.store(true, Ordering::Relaxed);
    }
}

impl Account {
    /// The program, if it can be asked something. That is worth trying as well when its state couldn't be told.
    pub(super) fn program(&self) -> Option<&PathBuf> {
        match self {
            Self::Stands(Standing::SignedIn(program) | Standing::Unsure(program, _)) => Some(program),
            _ => None,
        }
    }

    /// Whether all is there, for certain.
    pub(super) fn is_signed_in(&self) -> bool {
        matches!(self, Self::Stands(Standing::SignedIn(_)))
    }

    /// Whether it is about to be known.
    pub(super) fn is_being_looked_for(&self) -> bool {
        matches!(self, Self::Unknown | Self::Looking { .. })
    }

    /// The program said that nobody is signed in.
    pub(super) fn sign_out(&mut self) {
        if let Some(program) = self.program() {
            *self = Self::Stands(Standing::SignedOut(program.clone()));
        }
    }
}

/// The folder for the login of an agent that has its own here.
pub(super) fn home(kind: Kind) -> Option<PathBuf> {
    crate::settings::agent().filter(|_| kind.has_own_login())
}

impl Workspace {
    /// Finds out how the account stands. If all is well, `asks` has the question asked again that had no answer.
    pub(super) fn look_for_account(&mut self, asks: bool, cx: &mut Context<Self>) {
        let kind = self.agent_kind();
        let found = cx.background_spawn(async move { look(kind, home(kind).as_deref()) });
        let _task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| this.account_stands(found, asks, cx));
        });
        self.assistant.account = Account::Looking { _task };
        cx.notify();
    }

    /// Has the maker's script install the agent, and goes on to signing in.
    fn install_agent(&mut self, cx: &mut Context<Self>) {
        let kind = self.agent_kind();
        let done = cx.background_spawn(async move {
            install(kind)?;
            Ok(look(kind, home(kind).as_deref()))
        });
        let _task = cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| this.agent_installed(done, cx));
        });
        self.assistant.account = Account::Installing { _task };
        self.assistant.not_mended = None;
        cx.notify();
    }

    fn agent_installed(&mut self, done: Result<Standing, String>, cx: &mut Context<Self>) {
        match done {
            Ok(Standing::SignedOut(program)) => self.sign_in_to_assistant(program, cx),
            Ok(Standing::Missing) => {
                self.account_stands(Standing::Missing, false, cx);
                let name = self.agent_kind().name();
                self.assistant.not_mended = Some(format!("{name} was installed, but it couldn't be found."));
            }
            Ok(found) => self.account_stands(found, true, cx),
            Err(why) => {
                self.account_stands(Standing::Missing, false, cx);
                self.assistant.not_mended = Some(why);
            }
        }
    }

    fn account_stands(&mut self, found: Standing, asks: bool, cx: &mut Context<Self>) {
        self.assistant.account = Account::Stands(found);
        self.assistant.asks_when_ready &= self.assistant.account.program().is_some();
        if asks && self.assistant.account.program().is_some() {
            self.ask_the_last_again(cx);
        }
        cx.notify();
    }

    /// Has the agent sign the user in, and then answers what was asked already.
    fn sign_in_to_assistant(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        let kind = self.agent_kind();
        let given_up = Arc::new(AtomicBool::new(false));
        let watched = given_up.clone();
        // On a thread of its own, as it waits for as long as the user takes in the browser.
        let (tell, done) = async_channel::bounded(1);
        let (pass_on, link) = async_channel::bounded(1);
        thread::spawn(move || {
            let home = home(kind);
            let done = sign_in(kind, &program, home.as_deref(), &watched, |link| {
                drop(pass_on.try_send(link))
            });
            // The link is not waited for any more either.
            drop(pass_on);
            tell.send_blocking((done, program))
        });
        let _task = cx.spawn(async move |this, cx| {
            if let Ok(link) = link.recv().await {
                let _ = this.update(cx, |this, cx| this.sign_in_at(link, cx));
            }
            let Ok((done, program)) = done.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => this.account_stands(Standing::SignedIn(program), true, cx),
                Err(why) => {
                    this.account_stands(Standing::SignedOut(program), false, cx);
                    this.assistant.not_mended = Some(why);
                }
            });
        });
        self.assistant.account = Account::SigningIn(SigningIn {
            link: None,
            given_up,
            _task,
        });
        self.assistant.not_mended = None;
        cx.notify();
    }

    /// The page to sign in on is known. It is opened at once, and can be opened again or in another browser.
    fn sign_in_at(&mut self, link: String, cx: &mut Context<Self>) {
        if let Account::SigningIn(signing_in) = &mut self.assistant.account {
            cx.open_url(&link);
            signing_in.link = Some(link);
            cx.notify();
        }
    }

    /// Has the agent bring itself up to date, and looks again.
    fn update_agent(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        let kind = self.agent_kind();
        let done = cx.background_spawn(async move { update(kind, &program) });
        let _task = cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                this.look_for_account(true, cx);
                this.assistant.not_mended = done.err();
            });
        });
        self.assistant.account = Account::Updating { _task };
        self.assistant.not_mended = None;
        cx.notify();
    }

    /// Has the agent end the login it has here, and looks again.
    fn sign_out_of_assistant(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        if self.assistant.talk.is_busy() {
            return self.flash("Wait for the answer or stop it, then sign out.", cx);
        }
        // The next account may have other models.
        (self.assistant.agent, self.assistant.models) = (None, None);
        let kind = self.agent_kind();
        let done = cx.background_spawn(async move { sign_out(kind, &program, home(kind).as_deref()) });
        let _task = cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                this.look_for_account(false, cx);
                if let Err(why) = done {
                    this.flash(why, cx);
                }
            });
        });
        self.assistant.account = Account::Looking { _task };
        cx.notify();
    }

    /// Goes back from waiting for the browser, and looks how the account stands now.
    fn give_up_signing_in(&mut self, cx: &mut Context<Self>) {
        self.look_for_account(false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::tests::{ask, talk},
        *,
    };

    #[test]
    fn only_an_agent_with_its_own_login_gets_a_folder() {
        let has = |kind: Kind| home(kind).is_some();
        assert!(!has(Kind::Claude) && !has(Kind::Codex) && has(Kind::Gemini));
    }

    #[gpui::test]
    fn giving_up_signing_in_looks_again(cx: &mut gpui::TestAppContext) {
        let (view, cx) = talk(cx);
        view.update(cx, |this, cx| {
            this.assistant.account = Account::SigningIn(SigningIn {
                link: None,
                given_up: Arc::default(),
                _task: Task::ready(()),
            });
            this.give_up_signing_in(cx);
            // Settings only shows it, so nothing else would look.
            assert!(matches!(this.assistant.account, Account::Looking { .. }));
            // Here nothing should ask the real program.
            this.assistant_is_signed_in();
        });
    }

    #[gpui::test]
    fn signing_out_waits_for_the_answer(cx: &mut gpui::TestAppContext) {
        let (view, cx) = talk(cx);
        view.update(cx, |this, cx| {
            ask(this, "Why?", cx);
            this.sign_out_of_assistant("/nowhere/agy".into(), cx);
            assert!(this.can_ask(), "it is answering");
        });
    }

    #[gpui::test]
    fn after_installing_the_user_signs_in_or_is_told_why_not(cx: &mut gpui::TestAppContext) {
        let (view, cx) = talk(cx);
        view.update(cx, |this, cx| {
            this.agent_installed(Err("Couldn't install Codex. Are you online?".into()), cx);
            assert!(matches!(this.assistant.account, Account::Stands(Standing::Missing)));
            assert!(this.assistant.not_mended.as_ref().unwrap().contains("online"));
            this.agent_installed(Ok(Standing::Missing), cx);
            assert!(
                this.assistant
                    .not_mended
                    .as_ref()
                    .unwrap()
                    .contains("couldn't be found")
            );
            this.agent_installed(Ok(Standing::SignedOut("/nowhere/codex".into())), cx);
            assert!(matches!(this.assistant.account, Account::SigningIn(_)));
            assert_eq!(this.assistant.not_mended, None);
            // Who has used it before is signed in already.
            this.agent_installed(Ok(Standing::SignedIn("/nowhere/codex".into())), cx);
            assert!(this.assistant.account.is_signed_in());
        });
    }
}
