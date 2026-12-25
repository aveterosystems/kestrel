//! Making a change to the footprint, undoing it, and checking the footprint again in the background.

use ecad_check::footprint::check;
use ecad_edit::footprint::Command;
use gpui::{AppContext, Context, Hsla, SharedString};

use crate::{footprint_editor::tools::next_free_number, workspace::Workspace};

impl Workspace {
    /// Makes a step of a command, and selects what it gives. Says why when it cannot be done.
    pub(crate) fn apply_to_footprint(&mut self, command: &Command, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return Err("No footprint is open.".into());
        };
        let selected = editor.history.apply(command).map_err(|e| e.to_string())?;
        editor.selection = selected;
        self.footprint_changed(cx);
        Ok(())
    }

    /// The same, saying in a note why it cannot be done.
    pub(super) fn edit_footprint_with(&mut self, command: &Command, cx: &mut Context<Self>) {
        if let Err(why) = self.apply_to_footprint(command, cx) {
            self.flash(why, cx);
        }
    }

    /// Takes back the last step, or does again the last one taken back.
    pub(super) fn step_footprint(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let name = if back {
            editor.history.to_undo()
        } else {
            editor.history.to_redo()
        };
        let Some(name) = name else {
            return self.flash(if back { "Nothing to undo." } else { "Nothing to redo." }, cx);
        };
        if back {
            editor.history.undo();
        } else {
            editor.history.redo();
        }
        // Numbers of things hold only for the footprint they were taken from.
        editor.selection.clear();
        self.footprint_changed(cx);
        self.flash(
            format!("{} {}.", if back { "Undid" } else { "Redid" }, name.to_lowercase()),
            cx,
        );
    }

    /// Draws the footprint as it is now, and checks it again.
    pub(super) fn footprint_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.footprint.open.as_deref_mut() {
            editor.hovered = None;
            editor.next_number = next_free_number(editor.history.footprint());
        }
        self.draw_footprint(cx);
        self.check_footprint(cx);
        self.fill_browser(cx);
        cx.notify();
    }

    /// Checks the footprint in the background, unless that is done for this version.
    fn check_footprint(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let version = editor.history.version();
        if editor.checked == Some(version) {
            return;
        }
        let (footprint, layers) = (editor.history.footprint().clone(), editor.history.layers().clone());
        let found = cx.background_spawn(async move { check(&footprint, &layers) });
        editor.checking = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.footprint.open.as_deref_mut() else {
                    return;
                };
                if editor.history.version() == version {
                    (editor.findings, editor.checked, editor.checking) = (found, Some(version), None);
                    cx.notify();
                }
            });
        }));
    }
}

impl Workspace {
    /// How the footprint stands, for the foot of the window: a colour and a few words.
    pub(crate) fn footprint_checks_status(&self) -> Option<(Hsla, SharedString)> {
        let editor = self.footprint.open.as_deref().filter(|_| self.in_footprint())?;
        if editor.checked != Some(editor.history.version()) {
            return Some((self.theme.ink3, "Checking".into()));
        }
        Some(match editor.findings.len() {
            0 => (self.theme.ok, "No problems".into()),
            1 => (self.theme.warn, "1 problem".into()),
            n => (self.theme.warn, format!("{n} problems").into()),
        })
    }
}
