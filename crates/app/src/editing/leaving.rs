//! Asking before changes are lost, and going on once they are safe.

use std::path::PathBuf;

use ecad_compare::versions::Revision;
use gpui::{Context, PromptButton, PromptLevel, Window};

use crate::{editing::documents::Document, workspace::Workspace};

/// What to do once the changes are safe, or the user does not want them.
pub(crate) enum Then {
    Nothing,
    Close,
    Quit,
    /// Starts again as the newer build that waits.
    Restart,
    Open(PathBuf),
    /// Asks where an empty project goes, and opens it.
    New,
    /// Keeps the files as a version, under this message.
    KeepVersion(String),
    /// Makes the project what it was in a version.
    BringBack(Revision),
}

/// Something to ask the user.
pub(crate) struct Question<'a> {
    pub level: PromptLevel,
    pub words: String,
    pub detail: String,
    pub answers: &'a [PromptButton],
}

impl Workspace {
    /// Asks what to do with changes that are not saved, if there are any, and then does the next thing.
    pub(crate) fn leave(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(then, Then::Nothing) {
            return;
        }
        self.put_back(cx);
        self.show_proposal(false, cx);
        let unsaved = self.unsaved();
        if unsaved.is_empty() {
            return self.go_on(then, window, cx);
        }
        let drop = PromptButton::new("Don't save");
        let cancel = PromptButton::cancel("Cancel");
        let refused = unsaved.iter().find_map(|which| Some((*which, self.refuses(*which)?)));
        let question = match refused {
            None => Question {
                level: PromptLevel::Warning,
                words: format!("Save the changes to {}?", self.file_names(&unsaved)),
                detail: "Unsaved changes will be lost.".into(),
                answers: &[PromptButton::ok("Save"), drop, cancel],
            },
            Some((which, why)) => Question {
                level: PromptLevel::Warning,
                words: format!(
                    "The changes to {} can't be saved and will be lost.",
                    self.file_name(which)
                ),
                detail: why.into(),
                answers: &[drop, cancel],
            },
        };
        let can = refused.is_none();
        self.ask(question, window, cx, move |this, answer, window, cx| {
            match answer + usize::from(!can) {
                0 => this.save(then, window, cx),
                1 => {
                    // Another design may still fail to open, and then the changes stay.
                    if !matches!(then, Then::Open(_) | Then::New) {
                        this.editing.recovery.forget();
                    }
                    this.go_on(then, window, cx);
                }
                _ => {}
            }
        });
    }

    /// Saves what has changed, if anything, and does the next thing. Unlike when leaving, nothing may be left out.
    pub(crate) fn save_first(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        self.put_back(cx);
        self.show_proposal(false, cx);
        let refused = |which: &Document| Some((self.file_name(*which), self.refuses(*which)?));
        if let Some((name, why)) = self.unsaved().iter().find_map(refused) {
            return self.flash(format!("Can't save {name}. {why}"), cx);
        }
        match self.has_changes() {
            true => self.save(then, window, cx),
            false => self.go_on(then, window, cx),
        }
    }

    /// Whether the window may go at once. If not, the user is asked about the changes first.
    pub(crate) fn may_go(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // The editors' libraries come first, as each is asked about on its own.
        if self.footprint.open.as_ref().is_some_and(|editor| editor.has_changes()) {
            self.save_footprint_first(move |this, window, cx| this.leave(then, window, cx), window, cx);
            return false;
        }
        if self.symbol.open.as_ref().is_some_and(|editor| editor.has_changes()) {
            self.save_symbol_first(move |this, window, cx| this.leave(then, window, cx), window, cx);
            return false;
        }
        let may = !self.has_changes();
        if !may {
            self.leave(then, window, cx);
        }
        may
    }

    fn go_on(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        match then {
            Then::Nothing => {}
            Then::Close => window.remove_window(),
            Then::Quit => cx.quit(),
            Then::Restart => self.restart(cx),
            Then::New => self.ask_for_new_project(window, cx),
            Then::Open(path) => self.read_file(path, None, window, cx),
            Then::KeepVersion(message) => self.keep_version(message, cx),
            Then::BringBack(version) => self.bring_version_back(version, window, cx),
        }
    }

    /// Asks one thing at a time.
    pub(crate) fn ask(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.editing.asking.is_some() {
            return;
        }
        let Question {
            level,
            words,
            detail,
            answers,
        } = question;
        let answer = window.prompt(level, &words, Some(&detail), answers, cx);
        self.editing.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.editing.asking = None;
                if let Ok(answer) = answer {
                    act(this, answer, window, cx);
                }
            });
        }));
    }
}
