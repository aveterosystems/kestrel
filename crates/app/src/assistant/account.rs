//! Whether Claude Code is installed and signed in. Signing in is done by Claude Code itself, in the browser.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use ecad_assist::{find, is_signed_in, sign_in};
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
    /// Claude Code isn't on this computer.
    Missing,
    SignedOut(PathBuf),
    SigningIn {
        _until: SigningIn,
    },
    SignedIn(PathBuf),
    /// It could not be told, and why.
    Failed(String),
}

/// On its way in the browser. It is given up when this goes.
pub(super) struct SigningIn {
    given_up: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for SigningIn {
    fn drop(&mut self) {
        self.given_up.store(true, Ordering::Relaxed);
    }
}

impl Workspace {
    /// Finds out how the account stands, once the panel is looked at.
    pub(super) fn look_for_account(&mut self, cx: &mut Context<Self>) {
        let found = cx.background_spawn(async {
            let Some(program) = find() else {
                return Account::Missing;
            };
            match is_signed_in(&program) {
                Ok(true) => Account::SignedIn(program),
                Ok(false) => Account::SignedOut(program),
                Err(why) => Account::Failed(why),
            }
        });
        let _task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.assistant.account = found;
                cx.notify();
            });
        });
        self.assistant.account = Account::Looking { _task };
    }

    /// Has Claude Code sign the user in, and then answers what was asked already.
    pub(super) fn sign_in_to_assistant(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        let given_up = Arc::new(AtomicBool::new(false));
        let watched = given_up.clone();
        // On a thread of its own, as it waits for as long as the user takes in the browser.
        let (tell, done) = async_channel::bounded(1);
        thread::spawn(move || tell.send_blocking((sign_in(&program, &watched), program)));
        let _task = cx.spawn(async move |this, cx| {
            let Ok((done, program)) = done.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => {
                    this.assistant.account = Account::SignedIn(program);
                    this.ask_the_last_again(cx);
                    cx.notify();
                }
                Err(why) => {
                    this.assistant.account = Account::SignedOut(program);
                    this.flash(why, cx);
                }
            });
        });
        self.assistant.account = Account::SigningIn {
            _until: SigningIn { given_up, _task },
        };
        cx.notify();
    }

    /// Goes back from waiting for the browser.
    pub(super) fn give_up_signing_in(&mut self, cx: &mut Context<Self>) {
        self.assistant.account = Account::Unknown;
        cx.notify();
    }
}
