//! Saving the whole project under another name, to go on with that or only to have a copy.

use std::path::PathBuf;

use ecad_kicad::ProjectFiles;
use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use super::saving::Question;
use crate::workspace::Workspace;

/// A folder with more than this in it may be more than a project, so the user is asked first.
const MANY_FILES: usize = 5_000;
const MANY_BYTES: u64 = 500_000_000;

impl Workspace {
    /// Asks for a name and copies the project there with the changes that are not saved. With `go_over` the copy is
    /// then the open design, and the original stays as it was saved last.
    pub(crate) fn save_project_as(&mut self, go_over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else { return };
        if let Err(e) = self.save_setup() {
            self.flash(format!("The simulation setup could not be saved: {e}"), cx);
        }
        let project = file.parent().unwrap_or(&file);
        let around = project.parent().unwrap_or(project);
        let asked = cx.prompt_for_new_path(around, Some(&format!("{} copy", self.design.name)));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut to))) = asked.await else { return };
            if to
                .extension()
                .is_some_and(|e| e.to_string_lossy().starts_with("kicad_"))
            {
                to.set_extension("");
            }
            let from = file.clone();
            let found = cx.background_spawn(async move { ProjectFiles::beside(&from) }).await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                Err(e) => this.flash(format!("The project could not be copied. {e}"), cx),
                Ok(files) if files.count() > MANY_FILES || files.bytes > MANY_BYTES => {
                    this.ask_about_size(files, to, go_over, window, cx);
                }
                Ok(files) => this.copy_project(files, to, go_over, window, cx),
            });
        })
        .detach();
    }

    fn ask_about_size(
        &mut self,
        files: ProjectFiles,
        to: PathBuf,
        go_over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = Question {
            level: PromptLevel::Info,
            words: "Copy everything in the project's folder?".into(),
            detail: format!(
                "It holds {} files, {} MB together.",
                files.count(),
                files.bytes / 1_000_000
            ),
            answers: &[PromptButton::ok("Copy"), PromptButton::cancel("Cancel")],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            if answer == 0 {
                this.copy_project(files, to, go_over, window, cx);
            }
        });
    }

    fn copy_project(
        &mut self,
        files: ProjectFiles,
        to: PathBuf,
        go_over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.file.clone() else { return };
        self.put_back(cx);
        if self.has_old_areas_to_save() {
            let copy = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.copy_project(files, to, go_over, window, cx);
            };
            return self.fill_and_save(copy, window, cx);
        }
        let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let kind = open.extension().unwrap_or_default().to_string_lossy();
        let new = to.join(format!("{name}.{kind}"));
        let revision = self.editing.revision;
        let edited = self.design.file.clone().filter(|_| self.has_changes());
        let board = self.editing.history().board().clone();
        let copied = cx.background_spawn(async move {
            let board = edited.map(|file| match file.refuses() {
                Some(why) => Err(why.to_owned()),
                None => file.text(&board).map(|text| (file.path.clone(), text)),
            });
            let edited = board.transpose()?.into_iter().collect();
            files.copy_to(&to, edited).map_err(|e| e.to_string())
        });
        self.flash(format!("Copying the project to {name}."), cx);
        cx.spawn_in(window, async move |this, cx| {
            let copied = copied.await;
            let _ = this.update_in(cx, |this, window, cx| match copied {
                Err(why) => this.flash(format!("The project could not be copied. {why}"), cx),
                Ok(()) if !go_over => this.flash(format!("Saved a copy as {name}."), cx),
                // Another design was opened meanwhile.
                Ok(()) if this.file.as_ref() != Some(&open) => {}
                // What was changed until then is in the copy.
                Ok(()) if this.editing.revision == revision => this.read_file(new, None, window, cx),
                Ok(()) => this.open_file(new, window, cx),
            });
        })
        .detach();
    }

    /// Why the project cannot be copied, in words for the user.
    pub(super) fn why_not_copy(&self) -> Option<String> {
        self.file
            .is_none()
            .then(|| "The example has no files, so it cannot be copied.".into())
    }
}
