//! Writing the schematic and the board to their files.

use std::panic::{AssertUnwindSafe, catch_unwind};

use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use crate::{
    design::{board_file::Saving, schematic_file::SheetsSaved},
    editing::{
        documents::Document,
        leaving::{Question, Then},
    },
    workspace::Workspace,
};

/// What is left to save, and what comes after that.
struct Job {
    left: Vec<Document>,
    /// The names of the files that have been saved.
    done: Vec<String>,
    /// KiCad has one of them open as well.
    is_elsewhere: bool,
    then: Then,
}

/// What came of saving one document.
enum Saved {
    Schematic(SheetsSaved),
    Board(Saving),
}

impl Workspace {
    /// Why there is nothing to save or it cannot be saved, in words for the user.
    pub(super) fn why_not_save(&self) -> Option<String> {
        let design = &self.design;
        if design.file.is_none() && design.schematic_file.is_none() {
            let has_something = design.has_board || !design.schematic.instances.is_empty();
            let why = if has_something {
                "The example has no file, so it cannot be saved."
            } else {
                "There is nothing to save."
            };
            return Some(why.into());
        }
        let unsaved = self.unsaved();
        if unsaved.is_empty() {
            return Some("There is nothing new to save.".into());
        }
        let refused = |which: &Document| Some((self.file_name(*which), self.refuses(*which)?));
        let refused: Vec<_> = unsaved.iter().filter_map(refused).collect();
        let (name, why) = refused.first().filter(|_| refused.len() == unsaved.len())?;
        Some(format!("{name} cannot be saved. {why}"))
    }

    /// Saves what has changed to its files, and then does the next thing.
    pub(crate) fn save(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let left = self.savable();
        let damaged: Vec<Document> = left.iter().copied().filter(|which| self.repairs(*which) > 0).collect();
        let job = Job {
            left,
            done: vec![],
            is_elsewhere: false,
            then,
        };
        if damaged.is_empty() || self.editing.repairs_known {
            return self.write(job, false, window, cx);
        }
        let places = match damaged.iter().map(|which| self.repairs(*which)).sum() {
            1 => "One place".to_owned(),
            many => format!("{many} places"),
        };
        let question = Question {
            level: PromptLevel::Warning,
            words: format!(
                "{} was damaged. Save it as it is shown here?",
                self.file_names(&damaged)
            ),
            detail: format!("{places} had to be put right to read it. The file as it was is kept beside it."),
            answers: &[PromptButton::ok("Save"), PromptButton::cancel("Cancel")],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            if answer == 0 {
                this.editing.repairs_known = true;
                this.write(job, false, window, cx);
            }
        });
    }

    /// Writes the next document. `over` is for files that another program has written meanwhile.
    fn write(&mut self, job: Job, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&which) = job.left.first() else {
            return self.all_written(job, window, cx);
        };
        if which == Document::Board && self.has_old_areas_to_save() {
            return self.fill_and_save(move |this, window, cx| this.write(job, over, window, cx), window, cx);
        }
        // One after the other, or the older state could be the one that stays.
        let before = self.editing.saving.take();
        let edition = self.edition;
        self.editing.saving = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(before) = before {
                before.await;
            }
            let work = this.update_in(cx, |this, window, cx| {
                // The window may have another design by now.
                if this.edition != edition {
                    return None;
                }
                // There may have been another edit while the last one was written.
                if which == Document::Board && this.has_old_areas_to_save() {
                    this.fill_and_save(move |this, window, cx| this.write(job, over, window, cx), window, cx);
                    return None;
                }
                Some((job, this.to_write(which, over)?))
            });
            let Ok(Some((job, (version, work)))) = work else { return };
            let done = cx.background_spawn(async move { work() }).await;
            let _ = this.update_in(cx, |this, window, cx| this.written(done, version, job, window, cx));
        }));
    }

    /// What to do away from the interface to save a document as it is now, and which state of it that is.
    fn to_write(&self, which: Document, over: bool) -> Option<(u64, Box<dyn FnOnce() -> Saved + Send>)> {
        let fault = || Saving::Failed("There is a fault in this program.".into());
        Some(match which {
            Document::Board => {
                let (file, editing) = (self.design.file.clone()?, &self.editing);
                let known = editing.known.filter(|_| !over);
                let board = editing.history.board().clone();
                let work = move || {
                    let work = AssertUnwindSafe(|| file.save(&board, known));
                    Saved::Board(catch_unwind(work).unwrap_or_else(|_| fault()))
                };
                (editing.history.version(), Box::new(work))
            }
            Document::Schematic => {
                let (file, history) = (self.design.schematic_file.clone()?, self.drafting.history());
                let known = (!over).then(|| self.design.sheet_files.clone());
                let (schematic, written) = (history.schematic().clone(), self.drafting.written.clone());
                let work = move || {
                    let work = AssertUnwindSafe(|| file.save(&schematic, &written, known.as_deref()));
                    Saved::Schematic(catch_unwind(work).unwrap_or_else(|_| SheetsSaved {
                        done: fault(),
                        stamps: vec![],
                        written,
                    }))
                };
                (history.version(), Box::new(work))
            }
        })
    }

    fn written(&mut self, saved: Saved, version: u64, mut job: Job, window: &mut Window, cx: &mut Context<Self>) {
        let done = match saved {
            Saved::Board(done) => {
                if let Saving::Done { stamp, .. } = done {
                    (self.editing.saved, self.editing.known) = (version, stamp);
                }
                done
            }
            Saved::Schematic(saved) => self.sheets_written(saved, version, cx),
        };
        let name = job.left.first().map_or(String::new(), |which| self.file_name(*which));
        match done {
            Saving::Done { elsewhere, .. } => {
                job.is_elsewhere |= elsewhere;
                job.left.remove(0);
                job.done.push(name);
                self.write(job, false, window, cx);
            }
            Saving::ChangedOnDisk(name) => {
                let question = Question {
                    level: PromptLevel::Warning,
                    words: format!("Another program has changed {name} since it was opened."),
                    detail: "Saving writes over what it did. The file as it is now is kept beside it.".into(),
                    answers: &[PromptButton::new("Save anyway"), PromptButton::cancel("Cancel")],
                };
                self.ask(question, window, cx, move |this, answer, window, cx| {
                    if answer == 0 {
                        this.write(job, true, window, cx);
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

    /// Everything is in its files.
    fn all_written(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        // What was changed meanwhile gets a copy that knows the files as they are now.
        self.editing.recovery.forget();
        self.keep_recovery(cx);
        let open = if job.is_elsewhere {
            " KiCad has it open as well, and would write over it."
        } else {
            ""
        };
        self.flash(format!("Saved {}.{open}", job.done.join(" and ")), cx);
        // There may be new changes by now.
        self.leave(job.then, window, cx);
    }
}
