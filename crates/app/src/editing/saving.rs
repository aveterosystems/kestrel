//! Writing the board to its file, and asking before changes are lost.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use crate::{design::board_file::Saving, workspace::Workspace};

/// What to do once the changes are safe, or the user does not want them.
pub(crate) enum Then {
    Nothing,
    Close,
    Quit,
    Open(PathBuf),
}

/// Something to ask the user.
pub(super) struct Question<'a> {
    pub level: PromptLevel,
    pub words: String,
    pub detail: String,
    pub answers: &'a [PromptButton],
}

impl Workspace {
    /// Why the board cannot be saved, in words for the user.
    pub(super) fn why_not_save(&self) -> Option<String> {
        if !self.design.has_board {
            return Some("There is no board to save.".into());
        }
        let Some(file) = &self.design.file else {
            return Some("The example has no file, so it cannot be saved.".into());
        };
        if let Some(why) = file.refuses() {
            return Some(format!("{} cannot be saved. {why}", file.name()));
        }
        (!self.has_changes()).then(|| "There is nothing new to save.".into())
    }

    /// Whether there are changes that would be lost. Nobody expects to keep those to the example.
    pub(crate) fn has_changes(&self) -> bool {
        self.editing.is_unsaved() && self.design.file.is_some()
    }

    /// Saves the board to its file, and then does the next thing.
    pub(crate) fn save(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.design.file.clone() else { return };
        let damaged = file.repairs;
        if damaged == 0 || self.editing.repairs_known {
            return self.write(then, false, window, cx);
        }
        let places = if damaged == 1 {
            "One place"
        } else {
            &format!("{damaged} places")
        };
        let question = Question {
            level: PromptLevel::Warning,
            words: format!("{} was damaged. Save it as it is shown here?", file.name()),
            detail: format!("{places} had to be put right to read it. The file as it was is kept beside it."),
            answers: &[PromptButton::ok("Save"), PromptButton::cancel("Cancel")],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            if answer == 0 {
                this.editing.repairs_known = true;
                this.write(then, false, window, cx);
            }
        });
    }

    /// Asks what to do with changes that are not saved, if there are any, and then does the next thing.
    pub(crate) fn leave(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(then, Then::Nothing) {
            return;
        }
        self.put_back(cx);
        let file = self.design.file.clone().filter(|_| self.has_changes());
        let Some(file) = file else {
            return self.go_on(then, window, cx);
        };
        let drop = PromptButton::new("Don't save");
        let cancel = PromptButton::cancel("Cancel");
        let can = file.refuses().is_none();
        let question = if can {
            Question {
                level: PromptLevel::Warning,
                words: format!("Save the changes to {}?", file.name()),
                detail: "They are lost if you do not save them.".into(),
                answers: &[PromptButton::ok("Save"), drop, cancel],
            }
        } else {
            Question {
                level: PromptLevel::Warning,
                words: format!("The changes to {} cannot be saved, and will be lost.", file.name()),
                detail: file.refuses().unwrap_or_default().into(),
                answers: &[drop, cancel],
            }
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            match answer + usize::from(!can) {
                0 => this.save(then, window, cx),
                1 => {
                    // Another design may still fail to open, and then the changes stay.
                    if !matches!(then, Then::Open(_)) {
                        this.editing.recovery.forget();
                    }
                    this.go_on(then, window, cx);
                }
                _ => {}
            }
        });
    }

    /// Whether the window may go at once. If not, the user is asked about the changes first.
    pub(crate) fn may_go(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) -> bool {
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
            Then::Open(path) => self.read_file(path, None, window, cx),
        }
    }

    /// `over` is for a file that another program has written meanwhile.
    fn write(&mut self, then: Then, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.design.file.clone() else { return };
        if self.has_old_areas_to_save() {
            return self.fill_and_save(move |this, window, cx| this.save(then, window, cx), window, cx);
        }
        // One after the other, or the older board could be the one that stays.
        let before = self.editing.saving.take();
        self.editing.saving = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(before) = before {
                before.await;
            }
            let now = this.update(cx, |this, _| {
                let editing = &this.editing;
                let known = editing.known.filter(|_| !over);
                let now = (editing.history.board().clone(), editing.history.version(), known);
                // There may have been another edit while the last one was written.
                (!this.has_old_areas_to_save()).then_some(now)
            });
            let (board, version, known) = match now {
                Ok(Some(now)) => now,
                Ok(None) => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.fill_and_save(move |this, window, cx| this.save(then, window, cx), window, cx);
                    });
                    return;
                }
                // The window may be gone by now.
                Err(_) => return,
            };
            let work = move || file.save(&board, known);
            let done = cx
                .background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) })
                .await;
            let done = done.unwrap_or_else(|_| Saving::Failed("There is a fault in this program.".into()));
            let _ = this.update_in(cx, |this, window, cx| this.written(done, version, then, window, cx));
        }));
    }

    fn written(&mut self, done: Saving, version: u64, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.design.file.as_ref().map_or(String::new(), |f| f.name());
        match done {
            Saving::Done { stamp, elsewhere } => {
                (self.editing.saved, self.editing.known) = (version, stamp);
                // What was changed meanwhile gets a copy that knows the file as it is now.
                self.editing.recovery.forget();
                self.keep_recovery(cx);
                let open = if elsewhere {
                    " KiCad has it open as well, and would write over it."
                } else {
                    ""
                };
                self.flash(format!("Saved {name}.{open}"), cx);
                // There may be new changes by now.
                self.leave(then, window, cx);
            }
            Saving::ChangedOnDisk => {
                let question = Question {
                    level: PromptLevel::Warning,
                    words: format!("Another program has changed {name} since it was opened."),
                    detail: "Saving writes over what it did. The file as it is now is kept beside it.".into(),
                    answers: &[PromptButton::new("Save anyway"), PromptButton::cancel("Cancel")],
                };
                self.ask(question, window, cx, move |this, answer, window, cx| {
                    if answer == 0 {
                        this.write(then, true, window, cx);
                    }
                });
            }
            Saving::Failed(why) => {
                let question = Question {
                    level: PromptLevel::Critical,
                    words: format!("{name} could not be saved."),
                    detail: format!("{why} Your changes are still here."),
                    answers: &[PromptButton::ok("OK")],
                };
                self.ask(question, window, cx, |_, _, _, _| {});
            }
        }
        cx.notify();
    }

    /// Asks one thing at a time.
    pub(super) fn ask(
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
