//! Asking before the changes of an editor are lost, which files may be written, and what undo and redo say.

use std::path::Path;

use gpui::{Context, PromptButton, PromptLevel, Window};

use crate::{editing::Question, workspace::Workspace};

/// What to do once the part is safe.
pub(crate) type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// How an editor saves, with what to do after, and forgets its changes.
pub(crate) struct Keeping {
    /// "footprint" or "symbol".
    pub what: &'static str,
    pub name: String,
    pub save: fn(&mut Workspace, Option<Then>, &mut Window, &mut Context<Workspace>),
    pub forget: fn(&mut Workspace),
}

impl Workspace {
    /// Asks whether to save a part's changes, then does `then` once they are saved or not wanted. Nothing is done if
    /// the user cancels.
    pub(crate) fn ask_to_save(&mut self, keeping: Keeping, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question {
            level: PromptLevel::Warning,
            words: format!("Save the changes to the {} {}?", keeping.what, keeping.name),
            detail: "Unsaved changes will be lost.".into(),
            answers: &[
                PromptButton::ok("Save"),
                PromptButton::new("Don't save"),
                PromptButton::cancel("Cancel"),
            ],
        };
        self.ask(question, window, cx, move |this, answer, window, cx| match answer {
            0 => (keeping.save)(this, Some(then), window, cx),
            1 => {
                (keeping.forget)(this);
                then(this, window, cx);
            }
            _ => {}
        });
    }
}

/// Whether a file is in the libraries KiCad comes with, which KiCad puts back with each update, so they are saved as
/// another file instead.
pub(crate) fn is_kicads_own(file: &Path, kicad: &Path) -> bool {
    file.starts_with(kicad)
}

/// What is said after undo or redo of the step `name`.
pub(crate) fn step_note(back: bool, name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|letter| letter.to_ascii_lowercase());
    let name: String = first.into_iter().chain(letters).collect();
    format!("{} {name}.", if back { "Undid" } else { "Redid" })
}
