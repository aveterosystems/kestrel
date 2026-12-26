//! Saving a version, and bringing one back.

use ecad_compare::versions::{Revision, bring_back, keep};
use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use crate::{
    editing::{Question, Then},
    workspace::Workspace,
};

impl Workspace {
    /// Saves the files as a version. They have to hold what is on show by now.
    pub(crate) fn keep_version(&mut self, message: String, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone().filter(|_| self.versions.working.is_none()) else {
            return;
        };
        if let Err(e) = self.save_setup() {
            return self.flash(format!("Couldn't save the simulation setup: {e}"), cx);
        }
        let kept = cx.background_spawn({
            let message = message.clone();
            async move { keep(&file, &message) }
        });
        self.versions.working = Some(cx.spawn(async move |this, cx| {
            let kept = kept.await;
            let _ = this.update(cx, |this, cx| {
                this.versions.working = None;
                match kept {
                    Ok(Some(id)) => {
                        this.versions.chosen = Some(id);
                        this.flash(format!("Saved version “{}”.", first_line(&message)), cx);
                    }
                    Ok(None) => this.flash("Nothing has changed since the last version.", cx),
                    Err(why) => this.flash(format!("Couldn't save a version. {why}"), cx),
                }
                this.list_versions(cx);
            });
        }));
    }

    /// Asks before a version takes the place of the open design.
    pub(crate) fn ask_to_bring_back(&mut self, version: Revision, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question {
            level: PromptLevel::Info,
            words: format!("Bring back “{}”?", version.subject),
            detail: "The design as it is now is saved as a version first, so you can go back to it.".into(),
            answers: &[PromptButton::ok("Bring back"), PromptButton::cancel("Cancel")],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            if answer == 0 {
                this.save_first(Then::BringBack(version), window, cx);
            }
        });
    }

    /// Makes the project what it was in a version, and opens it again.
    pub(crate) fn bring_version_back(&mut self, version: Revision, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone().filter(|_| self.versions.working.is_none()) else {
            return;
        };
        if let Err(e) = self.save_setup() {
            return self.flash(format!("Couldn't save the simulation setup: {e}"), cx);
        }
        let done = cx.background_spawn({
            let (file, version) = (file.clone(), version.clone());
            async move { bring_back(&file, &version) }
        });
        self.versions.working = Some(cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.versions.working = None;
                match done {
                    // Anything changed meanwhile is asked about, as with any other file.
                    Ok(true) => this.open_file(file, window, cx),
                    Ok(false) => this.flash(format!("The design already is as in “{}”.", version.subject), cx),
                    Err(why) => this.flash(format!("Couldn't bring it back. {why}"), cx),
                }
                this.list_versions(cx);
            });
        }));
    }
}

fn first_line(message: &str) -> &str {
    message.lines().next().unwrap_or_default()
}
