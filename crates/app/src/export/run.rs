//! Making the files and writing them in the background, on the board as it was when they were asked for.

use std::{io, path::Path, path::PathBuf, sync::Arc, time::Duration};

use ecad_fab::{Progress, Report, Set, Target, make_watched, strangers, write};
use gpui::{AsyncWindowContext, Context, PathPromptOptions, PromptButton, PromptLevel, WeakEntity, Window};

use super::{Outcome, Stage, Working, places::name_of, warnings::counted};
use crate::{
    background::{in_background, on_few_cores},
    checks::Found,
    layout::Rect,
    overlays::OverlayContent,
    settings::home::home,
    workspace::Workspace,
};

const FAULT: &str = "The files could not be made, because of a fault in this program.";
const STOPPED: &str = "Stopped. Nothing was written.";

/// How many files a question names.
const NAMED: usize = 4;

impl Workspace {
    pub(crate) fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(&self.export.stage, Stage::Done(outcome) if outcome.is_seen) {
            self.export.stage = Stage::Choosing;
        }
        (self.export.lists_unread, self.export.lists_findings) = (false, false);
        self.export.note = None;
        self.list_sets();
        self.open_overlay(OverlayContent::Export, Rect::default(), window, cx);
    }

    /// Does what the main button of the window does.
    pub(crate) fn export_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.export.stage {
            Stage::Choosing => self.export_files(window, cx),
            Stage::Working(_) => {}
            Stage::Done(_) => self.close_overlay(window, cx),
        }
    }

    /// Where the files go. `None` when the user has to say so first, as the board has no file.
    pub(super) fn export_target(&self) -> Option<Target> {
        let choices = &self.settings.export;
        choices
            .places
            .target(&self.board_path(), &self.design.name, choices.zip)
    }

    /// The board's file, or nothing for the example.
    pub(super) fn board_path(&self) -> PathBuf {
        self.design
            .file
            .as_ref()
            .map_or_else(PathBuf::new, |file| file.path.clone())
    }

    /// Asks where the files should go.
    pub(super) fn choose_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_zip = self.settings.export.zip;
        let board = self.board_path();
        let asked = if is_zip {
            let folder = board.parent().map_or_else(home, Path::to_owned);
            let name = format!("{}-fab.zip", self.design.name);
            let asked = cx.prompt_for_new_path(&folder, Some(&name));
            cx.background_executor()
                .spawn(async move { asked.await.map(|answer| answer.map(|path| path.map(as_zip))) })
        } else {
            let asked = cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some("Choose".into()),
            });
            let first = |paths: Vec<PathBuf>| paths.into_iter().next();
            cx.background_executor()
                .spawn(async move { asked.await.map(|answer| answer.map(|paths| paths.and_then(first))) })
        };
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = this.update(cx, |this, cx| match answer {
                Ok(Some(path)) => {
                    let target = if is_zip {
                        Target::Zip(path)
                    } else {
                        Target::Folder(path)
                    };
                    this.settings.export.places.choose(&board, &target);
                    this.export.note = None;
                    this.save_settings_soon(cx);
                    cx.notify();
                }
                Ok(None) => {}
                Err(e) => this.flash(format!("Could not ask for a place: {e}"), cx),
            });
        })
        .detach();
    }

    /// Makes the files of the board as it is now.
    fn export_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = &self.settings.export;
        if !choices.has_any() {
            self.export.note = Some("Choose at least one kind of file.".to_owned());
            return cx.notify();
        }
        let Some(target) = self.export_target() else {
            return self.choose_target(window, cx);
        };
        let earlier = choices.places.sums(&target);
        let unread = self.export.unread.clone();
        let options = choices.options(
            &self.design,
            self.export.without,
            self.settings.bom.now.choice(),
            unread,
        );
        let drawings = self.drawings(choices.schematic_pdf, choices.board_pdf, &options);
        let panel = match self.panel_files().transpose() {
            Ok(panel) => panel,
            Err(why) => {
                self.export.note = Some(why);
                return cx.notify();
            }
        };
        let before = choices.check_first.then(|| self.before());
        let checking = before.as_ref().map(|before| before.progress.clone());
        let board = self.design.fitted(&self.design.board);
        let step = self.step_file(&board, &options);
        let progress = Arc::new(Progress::default());
        let (watched, to) = (progress.clone(), target.clone());
        let work = move || {
            let found = match &before {
                Some(before) => Some(on_few_cores(|| before.run())?),
                None => None,
            };
            if let Some(refusal) = found.as_ref().and_then(refusal) {
                return Some((found, Err(refusal)));
            }
            // The PDFs say how far they have to go before the other files start, so the bar never goes back.
            let more = step.as_ref().map_or(0, |step| step.steps()) + usize::from(panel.is_some());
            watched.begin(drawings.steps() + more);
            let mut set = on_few_cores(|| make_watched(&board, &options, &watched))?;
            match on_few_cores(|| drawings.make(&watched))? {
                Ok(pdfs) => set.files.extend(pdfs),
                Err(why) => return Some((found, Err(why))),
            }
            if let Some(step) = &step {
                let (file, notes) = on_few_cores(|| step.make(&watched))?;
                set.files.push(file);
                set.findings.extend(notes);
            }
            if let Some(panel) = &panel {
                match panel.make() {
                    Ok((files, notes)) => {
                        set.files.extend(files);
                        set.findings.extend(notes);
                    }
                    Err(why) => return Some((found, Err(why))),
                }
                watched.step();
            }
            let others = strangers(&set, &to, &earlier);
            Some((found, Ok((set, others))))
        };
        let made = in_background(work, cx);
        let design = self.design.name.clone();
        let of_task = progress.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let done = match made.await {
                None => Err(FAULT.to_owned()),
                Some(None) => Err(STOPPED.to_owned()),
                Some(Some((found, made))) => {
                    if let Some(found) = found {
                        let _ = this.update(cx, |this, cx| this.take_found(found, cx));
                    }
                    match made {
                        Err(why) => Err(why),
                        Ok((set, others)) => put(set, &others, &target, of_task, &this, cx).await,
                    }
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.export_ended(design, target, done, cx);
                this.focus_export(window, cx);
            });
        });
        self.export.note = None;
        self.export.stage = Stage::Working(Working {
            percent: 0,
            checking,
            _tasks: [task, self.watch_export(progress.clone(), cx)],
            progress,
        });
        self.focus_export(window, cx);
        cx.notify();
    }

    /// Shows how far the files are now and then.
    fn watch_export(&self, progress: Arc<Progress>, cx: &mut Context<Self>) -> gpui::Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let now = (progress.fraction() * 100.0) as u32;
                let shown = this.update(cx, |this, cx| {
                    if let Stage::Working(working) = &mut this.export.stage
                        && working.percent != now
                    {
                        working.percent = now;
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        })
    }

    /// Asks the files on their way to stop. What becomes of them is said once they have.
    pub(super) fn stop_export(&mut self, cx: &mut Context<Self>) {
        if let Stage::Working(working) = &self.export.stage {
            working.stop();
            cx.notify();
        }
    }

    fn export_ended(&mut self, design: String, target: Target, done: Result<Report, String>, cx: &mut Context<Self>) {
        let is_shown = self.shows_export();
        self.export.lists_findings = false;
        match done {
            Ok(report) => {
                self.settings.export.places.wrote(&target, &report.sums);
                self.save_settings_soon(cx);
                if !is_shown {
                    let files = counted(report.files.len(), "file");
                    self.flash(format!("Wrote {files} of {design} to {}.", name_of(&target)), cx);
                }
                self.export.stage = Stage::Done(Outcome {
                    design,
                    target,
                    report,
                    is_seen: false,
                });
            }
            Err(why) => {
                self.export.stage = Stage::Choosing;
                if !is_shown {
                    self.flash(why.clone(), cx);
                }
                self.export.note = Some(why);
            }
        }
        cx.notify();
    }
}

/// Why no file is made after the checks, if none is.
fn refusal(found: &Found) -> Option<String> {
    match found.errors() {
        Err(why) => Some(format!("Nothing was made, as the checks could not run. {why}")),
        Ok(0) => None,
        Ok(errors) => Some(format!(
            "Nothing was made, as the checks found {}. They are in the tables of checks.",
            counted(errors, "error")
        )),
    }
}

/// Writes a set, and asks first if that would replace files of others. The error is in words for the user.
async fn put(
    set: Set,
    others: &[String],
    target: &Target,
    progress: Arc<Progress>,
    this: &WeakEntity<Workspace>,
    cx: &mut AsyncWindowContext,
) -> Result<Report, String> {
    if !others.is_empty() {
        let (words, detail) = question(others, target);
        let answers = [PromptButton::new("Replace"), PromptButton::cancel("Cancel")];
        let asked = this.update_in(cx, |_, window, cx| {
            window.prompt(PromptLevel::Warning, &words, Some(&detail), &answers, cx)
        });
        let Ok(asked) = asked else {
            return Err(STOPPED.to_owned());
        };
        if asked.await != Ok(0) {
            return Err("Nothing was written.".to_owned());
        }
    }
    let to = target.clone();
    let Ok(written) = this.update(cx, |_, cx| in_background(move || write(set, &to, &progress), cx)) else {
        return Err(STOPPED.to_owned());
    };
    let written = written.await.ok_or(FAULT)?;
    written.map_err(|error| why(&error, target))
}

fn question(others: &[String], target: &Target) -> (String, String) {
    let place = name_of(target);
    if matches!(target, Target::Zip(_)) {
        let detail = "It is not as an export from here has left it.".to_owned();
        return (format!("Replace {place}?"), detail);
    }
    let named = others.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
    let more = match others.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let detail = format!("They are not as an export from here has left them: {named}{more}.");
    (format!("Replace {} in {place}?", counted(others.len(), "file")), detail)
}

/// Why nothing was written, in words for the user.
fn why(error: &io::Error, target: &Target) -> String {
    use io::ErrorKind::{Interrupted, NotADirectory, PermissionDenied, ReadOnlyFilesystem, StorageFull};
    let place = name_of(target);
    match error.kind() {
        Interrupted => STOPPED.to_owned(),
        PermissionDenied | ReadOnlyFilesystem => {
            format!("Nothing was written, as you may not write to {place}. Choose another place.")
        }
        StorageFull => "Nothing was written, as the disk is full.".to_owned(),
        NotADirectory => format!("Nothing was written, as {place} is not in a folder. Choose another place."),
        _ => format!("Nothing was written to {place}. {error}."),
    }
}

/// The path with the ending that every program knows a zip file by.
fn as_zip(path: PathBuf) -> PathBuf {
    let is_zip = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("zip"));
    if is_zip {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".zip");
    name.into()
}
