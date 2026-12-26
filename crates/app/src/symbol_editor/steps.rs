//! Making a change to the symbol, undoing it, and checking the symbol again in the background.

use ecad_check::symbol::check;
use ecad_edit::symbol::{Command, Item, SymbolSetting};
use gpui::{AppContext, Context, Hsla, SharedString};

use crate::{library_editor::step_note, workspace::Workspace};

impl Workspace {
    /// Makes a step of a command, and selects what it gives. Says why when it cannot be done.
    pub(crate) fn apply_to_symbol(&mut self, command: &Command, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return Err("No symbol is open.".into());
        };
        if !editor.draws() && !only_fields(command) {
            return Err("This symbol takes its drawing from the one it extends. Edit that one instead.".into());
        }
        let selected = editor.history.apply(command).map_err(|e| e.to_string())?;
        // A pin's other functions are edited from its own panel, which must stay open.
        let keeps_pin = matches!(
            command,
            Command::AddAlternate(_) | Command::SetAlternate(..) | Command::RemoveAlternate(_)
        );
        if !keeps_pin {
            editor.selection = selected;
        }
        editor.show_selected_unit();
        self.symbol_changed(cx);
        Ok(())
    }

    /// The same, saying in a note why it cannot be done.
    pub(super) fn edit_symbol_with(&mut self, command: &Command, cx: &mut Context<Self>) {
        if let Err(why) = self.apply_to_symbol(command, cx) {
            self.flash(why, cx);
        }
    }

    /// Takes back the last step, or does again the last one taken back.
    pub(super) fn step_symbol(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(editor) = self.symbol.open.as_deref_mut() else {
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
        // Numbers of things hold only for the symbol they were taken from.
        editor.selection.clear();
        editor.keep_unit_sensible();
        self.symbol_changed(cx);
        self.flash(step_note(back, name), cx);
    }

    /// Draws the symbol as it is now, and checks it again.
    pub(super) fn symbol_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.symbol.open.as_deref_mut() {
            editor.pointing.hovered = None;
            editor.keep_unit_sensible();
        }
        self.draw_symbol(cx);
        self.check_symbol(cx);
        self.fill_browser(cx);
        cx.notify();
    }

    /// Checks the symbol in the background, unless that is done for this version.
    fn check_symbol(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let version = editor.history.version();
        if editor.checked == Some(version) {
            return;
        }
        let symbol = editor.history.symbol().clone();
        let found = cx.background_spawn(async move { check(&symbol) });
        editor.checking = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.symbol.open.as_deref_mut() else {
                    return;
                };
                if editor.history.version() == version {
                    (editor.findings, editor.checked, editor.checking) = (found, Some(version), None);
                    cx.notify();
                }
            });
        }));
    }

    /// How the symbol stands, for the foot of the window: a colour and a few words.
    pub(crate) fn symbol_checks_status(&self) -> Option<(Hsla, SharedString)> {
        let editor = self.symbol.open.as_deref().filter(|_| self.in_symbol())?;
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

/// Whether a command changes only fields and the name, which is all a symbol that extends another holds of its own.
fn only_fields(command: &Command) -> bool {
    let fields = |items: &[Item]| items.iter().all(|i| matches!(i, Item::Field(_)));
    match command {
        Command::Move { items, .. } | Command::Rotate { items, .. } | Command::Delete { items } => fields(items),
        Command::Set { items, .. } => fields(items),
        Command::AddField(_) | Command::Symbol(SymbolSetting::Name(_)) => true,
        _ => false,
    }
}
