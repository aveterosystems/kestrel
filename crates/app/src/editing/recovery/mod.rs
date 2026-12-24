//! A copy of the edited board, kept where the system has application data, for when the program or the machine
//! stops before it is saved.
//!
//! - `copy`: one copy on disk, and who holds it; `find`: the copies of a board that were left behind
//! - this file: when a copy is written and when it goes, and asking about one when its design is opened
//!
//! A copy is written a little after the last edit. It goes when the board is saved, when the user does not want to
//! save it, and when everything is undone.

mod copy;
mod find;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{AppContext, Context, PromptButton, PromptLevel, Task, Window};

use crate::{editing::saving::Question, settings, workspace::Workspace};
use copy::About;
pub(crate) use copy::RecoveryCopy;

/// How long the hand has to rest before a copy is written.
const REST: Duration = Duration::from_secs(2);
/// How many rests go by at most while the hand does not.
const MOST_RESTS: u32 = 10;

/// The recovery copy of the open design.
pub(crate) struct Recovery {
    /// The folder with all copies. Without one none are kept.
    pub(super) root: Option<PathBuf>,
    copy: Option<Arc<RecoveryCopy>>,
    writing: Option<Task<()>>,
    looking: Option<Task<()>>,
    /// The user knows that it cannot be written.
    told: bool,
}

impl Recovery {
    pub(crate) fn new(root: Option<PathBuf>) -> Self {
        Self {
            root,
            copy: None,
            writing: None,
            looking: None,
            told: false,
        }
    }

    /// Removes the copy, as the changes in it are safe or not wanted.
    pub(super) fn forget(&mut self) {
        self.writing = None;
        if let Some(copy) = self.copy.take() {
            copy.remove();
        }
    }
}

impl Default for Recovery {
    fn default() -> Self {
        Self::new(settings::recovery())
    }
}

impl Workspace {
    /// Sees to it that there is a copy of the changes soon, or none if there are no changes.
    pub(super) fn keep_recovery(&mut self, cx: &mut Context<Self>) {
        let file = self.design.file.as_ref().filter(|f| f.refuses().is_none());
        let Some(file) = file.filter(|_| self.has_changes()) else {
            return self.editing.recovery.forget();
        };
        let recovery = &mut self.editing.recovery;
        let Some(root) = &recovery.root else { return };
        if recovery.copy.is_none() {
            let about = About {
                path: find::real(&file.path),
                stamp: self.editing.known,
                repairs: file.repairs,
            };
            recovery.copy = Some(Arc::new(RecoveryCopy::new(root, about)));
        }
        if recovery.writing.is_some() {
            return;
        }
        recovery.writing = Some(cx.spawn(async move |this, cx| {
            loop {
                for _ in 0..MOST_RESTS {
                    let revision = this.update(cx, |this, _| this.editing.revision);
                    cx.background_executor().timer(REST).await;
                    if revision.is_err() || this.update(cx, |this, _| this.editing.revision).ok() == revision.ok() {
                        break;
                    }
                }
                let Ok(Some((revision, write))) = this.update(cx, |this, _| this.recovery_to_write()) else {
                    return;
                };
                let done = cx.background_spawn(async move { write() }).await;
                let again = this.update(cx, |this, cx| this.recovery_written(revision, done, cx));
                if !again.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// What to do away from the interface to write the board as it is now.
    fn recovery_to_write(&self) -> Option<(u64, impl FnOnce() -> Result<(), String> + Send + use<>)> {
        let (file, copy) = (self.design.file.clone()?, self.editing.recovery.copy.clone()?);
        let board = self.editing.history.board().clone();
        let has_old_areas = self.areas_are_old();
        let write = move || {
            let text = file.text(&board)?;
            copy.write(&text, has_old_areas).map_err(|e| e.to_string())
        };
        // A fault in this must not take down the board that it is a copy of.
        let write = || catch_unwind(AssertUnwindSafe(write)).unwrap_or(Err("There is a fault in this program.".into()));
        Some((self.editing.revision, write))
    }

    /// Whether the board has changed since, so that another copy has to follow.
    fn recovery_written(&mut self, revision: u64, done: Result<(), String>, cx: &mut Context<Self>) -> bool {
        let recovery = &mut self.editing.recovery;
        if let Err(why) = done
            && !std::mem::replace(&mut recovery.told, true)
        {
            self.flash(format!("Save soon: no recovery copy can be kept. {why}"), cx);
        }
        let again = self.editing.revision != revision;
        if !again {
            self.editing.recovery.writing = None;
        }
        again
    }

    /// Goes on with the copy that the design was just read from, or looks for one that was left behind.
    pub(crate) fn recovery_opened(&mut self, copy: Option<RecoveryCopy>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(copy) = copy {
            self.editing.recovery.copy = Some(Arc::new(copy));
            self.flash("Restored. Save it to keep the changes.", cx);
            self.refill_changes(&[], cx);
            return;
        }
        let (Some(root), Some(file)) = (self.editing.recovery.root.clone(), self.design.file.clone()) else {
            return;
        };
        let look = async move {
            let copy = find::find(&root, &file.path)?;
            let changed = Some(file.stamp) != copy.about.stamp;
            Some((copy, changed))
        };
        let edition = self.edition;
        let look = cx.background_spawn(look);
        self.editing.recovery.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let Some((copy, changed)) = look.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if this.edition == edition {
                    this.ask_about_recovery(copy, changed, window, cx);
                }
            });
        }));
    }

    /// `changed` says that the file is not as it was when the copy was made.
    fn ask_about_recovery(&mut self, copy: RecoveryCopy, changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((file, path)) = self.design.file.clone().zip(self.file.clone()) else {
            return;
        };
        let since = copy.written().and_then(|t| SystemTime::now().duration_since(t).ok());
        let mut detail = format!("They were made {} and are still here.", ago(since.unwrap_or_default()));
        if changed {
            detail += " The file has been written since then, and the restored board would not have what is new in it.";
        }
        let question = Question {
            level: PromptLevel::Info,
            words: format!("Restore the changes to {} that were not saved?", file.name()),
            detail,
            answers: &[
                PromptButton::ok("Restore"),
                PromptButton::new("Discard"),
                PromptButton::cancel("Later"),
            ],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| match answer {
            0 => this.read_file(path, Some(copy), window, cx),
            1 => {
                copy.remove();
                // Another window may have left one as well.
                this.recovery_opened(None, window, cx);
            }
            _ => {}
        });
    }
}

/// How long ago something was, in words.
fn ago(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    let (n, unit) = match minutes {
        0 => return "less than a minute ago".into(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_said_in_the_largest_unit_that_fits() {
        let said = |seconds| ago(Duration::from_secs(seconds));
        assert_eq!(said(59), "less than a minute ago");
        assert_eq!(said(60), "1 minute ago");
        assert_eq!(said(3 * 3600 + 59 * 60), "3 hours ago");
        assert_eq!(said(50 * 3600), "2 days ago");
    }
}
