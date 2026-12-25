//! Writing the footprint to its file, and asking before its changes are lost.
//!
//! The file is written from the text it was opened with, so that what is not understood stays as it was. A file of
//! KiCad's own libraries is never written over, as KiCad puts it back with each update: it is saved as another.

use std::path::{Path, PathBuf};

use ecad_edit::footprint::Command;
use ecad_kicad::write_footprint;
use gpui::{AppContext, Context, PromptButton, PromptLevel, Window};

use crate::{editing::Question, settings::home::home, workspace::Workspace};

/// What to do once the footprint is safe.
type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    /// Saves the footprint to its file, or asks for one if it has none that may be written.
    pub(crate) fn save_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_footprint_then(None, window, cx);
    }

    /// Asks where the footprint goes, and saves it there under the name of that file.
    pub(crate) fn save_footprint_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_where_footprint_goes(None, window, cx);
    }

    /// Does `then` once the footprint's changes are saved or the user does not want them. Nothing is done if they
    /// cancel.
    pub(crate) fn save_footprint_first(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.footprint.open.as_deref().filter(|e| e.has_changes()) else {
            return then(self, window, cx);
        };
        let question = Question {
            level: PromptLevel::Warning,
            words: format!("Save the changes to the footprint {}?", editor.name()),
            detail: "They are lost if you do not save them.".into(),
            answers: &[
                PromptButton::ok("Save"),
                PromptButton::new("Don't save"),
                PromptButton::cancel("Cancel"),
            ],
        };
        let then: Then = Box::new(then);
        self.ask(question, window, cx, move |this, answer, window, cx| match answer {
            0 => this.save_footprint_then(Some(then), window, cx),
            1 => {
                this.footprint.open = None;
                then(this, window, cx);
            }
            _ => {}
        });
    }

    fn save_footprint_then(&mut self, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref() else {
            return;
        };
        let kicad = &self.parts.places.folders.shared;
        match editor.file.clone().filter(|file| !is_kicads_own(file, kicad)) {
            Some(file) => self.write_footprint_file(file, then, window, cx),
            None => self.ask_where_footprint_goes(then, window, cx),
        }
    }

    fn ask_where_footprint_goes(&mut self, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref() else {
            return;
        };
        let kicad = &self.parts.places.folders.shared;
        let own = self.parts.places.own.as_ref().map(|own| own.footprints.clone());
        let beside = editor
            .file
            .as_deref()
            .filter(|f| !is_kicads_own(f, kicad))
            .and_then(Path::parent);
        let folder = beside.map(Path::to_owned).or(own).unwrap_or_else(home);
        let asked = cx.prompt_for_new_path(&folder, Some(&format!("{}.kicad_mod", editor.name())));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.save_footprint_to(path, then, window, cx));
        })
        .detach();
    }

    /// Saves under the name of the file, as KiCad finds a footprint by the name of its file.
    pub(super) fn save_footprint_to(
        &mut self,
        path: PathBuf,
        then: Option<Then>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = path.with_extension("kicad_mod");
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let Some(editor) = self.footprint.open.as_deref() else {
            return;
        };
        if name != editor.name() {
            let renamed = self.apply_to_footprint(&Command::Rename(name.into()), cx);
            if let Err(why) = renamed {
                return self.flash(why, cx);
            }
        }
        self.write_footprint_file(path, then, window, cx);
    }

    fn write_footprint_file(&mut self, path: PathBuf, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref() else {
            return;
        };
        let (text, layers) = (editor.text.clone(), editor.history.layers().clone());
        let (footprint, version) = (editor.history.footprint().clone(), editor.history.version());
        let at = path.clone();
        let write = cx.background_spawn(async move {
            let written = write_footprint(&text, &layers, &footprint).map_err(|e| e.to_string())?;
            std::fs::write(&at, &written).map_err(|e| e.to_string())?;
            Ok::<_, String>(written)
        });
        cx.spawn_in(window, async move |this, cx| {
            let written = write.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                match written {
                    Ok(_) => this.footprint_saved(path, version, cx),
                    Err(why) => return this.flash(format!("Could not save {name}: {why}"), cx),
                }
                this.flash(format!("Saved {name}."), cx);
                if let Some(then) = then {
                    then(this, window, cx);
                }
            });
        })
        .detach();
    }

    /// The file holds that version now. The text it was opened with stays what saving starts from, as the numbers
    /// of the history are of that text.
    fn footprint_saved(&mut self, path: PathBuf, version: u64, cx: &mut Context<Self>) {
        if let Some(editor) = self.footprint.open.as_deref_mut() {
            editor.file = Some(path);
            editor.saved = version;
        }
        cx.notify();
    }
}

/// Whether a file is in the libraries KiCad comes with.
fn is_kicads_own(file: &Path, kicad: &Path) -> bool {
    file.starts_with(kicad)
}
