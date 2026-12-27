//! A copy of what was changed, kept where the system has application data, for when the program or the machine
//! stops before it is saved.
//!
//! - `copy`: one copy on disk, and who holds it; `find`: the copies of a project that were left behind
//! - this file: when a copy is written and when it goes, and asking about one when its design is opened
//!
//! A copy is written a little after the last edit. It goes when everything is saved, when the user does not want to
//! save it, and when everything is undone.

mod copy;
mod find;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{AppContext, Context, PromptButton, PromptLevel, Task, Window};

use crate::{
    design::{board_file::Stamp, project_file, setup_file},
    editing::{documents::Document, leaving::Question},
    settings,
    workspace::Workspace,
};
pub(crate) use copy::{RecoveryCopy, Unsaved};

/// Work that writes a copy.
type Writing = Box<dyn FnOnce() -> Result<(), String> + Send>;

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
    pub(crate) fn keep_recovery(&mut self, cx: &mut Context<Self>) {
        // What is only proposed is no change of the user's.
        if self.is_trying() {
            return;
        }
        let savable = self.savable();
        let path = self.known_by().into_iter().next().filter(|_| !savable.is_empty());
        let Some(path) = path else {
            return self.editing.recovery.forget();
        };
        let repairs = savable.iter().map(|which| self.repairs(*which)).sum();
        let recovery = &mut self.editing.recovery;
        let Some(root) = &recovery.root else { return };
        if recovery.copy.is_none() {
            recovery.copy = Some(Arc::new(RecoveryCopy::new(root, path, repairs)));
        }
        if recovery.writing.is_some() {
            return;
        }
        recovery.writing = Some(cx.spawn(async move |this, cx| {
            loop {
                for _ in 0..MOST_RESTS {
                    let revisions = this.update(cx, |this, _| this.revisions());
                    cx.background_executor().timer(REST).await;
                    if revisions.is_err() || this.update(cx, |this, _| this.revisions()).ok() == revisions.ok() {
                        break;
                    }
                }
                let Ok(Some((revisions, write))) = this.update(cx, |this, _| this.recovery_to_write()) else {
                    return;
                };
                let done = cx.background_spawn(async move { write() }).await;
                let again = this.update(cx, |this, cx| this.recovery_written(revisions, done, cx));
                if !again.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// The files that a copy of this project is found by, the first one there is.
    fn known_by(&self) -> Vec<PathBuf> {
        let board = self.design.file.as_ref().map(|file| file.path.clone());
        board.into_iter().chain(self.design.demands.top_sheet.clone()).collect()
    }

    /// What to do away from the interface to write what is not saved as it is now.
    fn recovery_to_write(&self) -> Option<((u64, u64), Writing)> {
        let copy = self.editing.recovery.copy.clone()?;
        let texts = self.unsaved_texts(&self.savable());
        let has_old_areas = self.areas_are_old();
        let write = move || copy.write(texts()?, has_old_areas).map_err(|e| e.to_string());
        // A fault in this must not take down what it is a copy of.
        let write = || catch_unwind(AssertUnwindSafe(write)).unwrap_or(Err("Internal error.".into()));
        Some((self.revisions(), Box::new(write)))
    }

    /// Works out the text of every file that is not on disk as it should be, with what that is known by.
    pub(super) fn unsaved_texts(
        &self,
        which: &[Document],
    ) -> impl FnOnce() -> Result<Vec<Unsaved>, String> + Send + use<> {
        let schematic = self.design.schematic_file.clone();
        let schematic = schematic.filter(|_| which.contains(&Document::Schematic));
        let (sheets, written) = (
            self.drafting.history().schematic().clone(),
            self.drafting.written.clone(),
        );
        let known = self.design.sheet_files.clone();
        let board = self.design.file.clone().filter(|_| which.contains(&Document::Board));
        let (on_board, stamp) = (self.editing.history.board().clone(), self.editing.known);
        move || {
            let mut all: Vec<Unsaved> = vec![];
            if let Some(file) = board {
                let (path, made) = (file.path.clone(), file.written(&on_board)?);
                let beside = project_file::beside(&path);
                if let Some((path, text)) = file.project_text(&on_board, &made)? {
                    let (stamp, text) = (Stamp::of(&path), text.into_bytes());
                    all.push(Unsaved { path, stamp, text });
                }
                let text = made.to_bytes().into_owned();
                all.push(Unsaved { path, stamp, text });
                all.extend(file.rules.unsaved(&on_board).map(|text| Unsaved {
                    path: file.rules.path.clone(),
                    stamp: Stamp::of(&file.rules.path),
                    text: text.as_bytes().into(),
                }));
                let setup = setup_file::beside(&file.path);
                if let Some(text) = setup_file::text(&on_board, &setup) {
                    let (stamp, text) = (Stamp::of(&setup), text.into_bytes());
                    all.push(Unsaved {
                        path: setup,
                        stamp,
                        text,
                    });
                }
                if let Some(text) = project_file::text(&on_board, &beside)? {
                    let stamp = Stamp::of(&beside);
                    all.push(Unsaved {
                        path: beside,
                        stamp,
                        text,
                    });
                }
            }
            if let Some(file) = schematic {
                let texts = file.texts(&sheets, &written)?.into_iter();
                all.extend(texts.map(|(path, text)| {
                    let stamp = known.stamp(&path);
                    Unsaved { path, stamp, text }
                }));
                // The board may have something to say in the same file.
                let there = |path: &Path| {
                    let of_board = all.iter().find(|file| file.path == path)?;
                    Some(String::from_utf8_lossy(&of_board.text).into_owned())
                };
                if let Some((path, text)) = file.project_text(&sheets, there)? {
                    all.retain(|file| file.path != path);
                    let (stamp, text) = (Stamp::of(&path), text.into_bytes());
                    all.push(Unsaved { path, stamp, text });
                }
            }
            Ok(all)
        }
    }

    /// Whether something has changed since, so that another copy has to follow.
    fn recovery_written(&mut self, revisions: (u64, u64), done: Result<(), String>, cx: &mut Context<Self>) -> bool {
        let again = self.revisions() != revisions;
        let recovery = &mut self.editing.recovery;
        if let Err(why) = done
            && !std::mem::replace(&mut recovery.told, true)
        {
            self.flash(format!("Couldn't write a recovery copy. Save soon. {why}"), cx);
        }
        if !again {
            self.editing.recovery.writing = None;
        }
        again
    }

    /// Goes on with the copy that the design was just read from, or looks for one that was left behind.
    pub(crate) fn recovery_opened(&mut self, copy: Option<RecoveryCopy>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(copy) = copy {
            self.editing.recovery.copy = Some(Arc::new(copy));
            self.flash("Restored. Save to keep the changes.", cx);
            self.refill_changes(&[], cx);
            return;
        }
        let Some(root) = self.editing.recovery.root.clone() else {
            return;
        };
        let paths = self.known_by();
        let look = async move {
            let copy = paths.iter().find_map(|path| find::find(&root, path))?;
            let is_changed = copy.about.files.iter().any(|file| Stamp::of(&file.path) != file.stamp);
            Some((copy, is_changed))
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
        let Some(path) = self.file.clone() else { return };
        let names = copy.about.files.iter().filter_map(|file| file.path.file_name());
        let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
        let since = copy.written().and_then(|t| SystemTime::now().duration_since(t).ok());
        let mut detail = format!("Last changed {}.", ago(since.unwrap_or_default()));
        if changed {
            detail += " The file has been saved since then. Restoring would lose those newer changes.";
        }
        let question = Question {
            level: PromptLevel::Info,
            words: format!("Restore unsaved changes to {}?", names.join(" and ")),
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
pub(crate) fn ago(time: Duration) -> String {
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
