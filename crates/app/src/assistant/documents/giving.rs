//! What the user makes of a document that is asked for: allowing the web, giving a PDF, or having none.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use gpui::{Context, PathPromptOptions, Window};

use super::getting::{Given, Wanted};
use crate::{background::in_background, workspace::Workspace};

impl Workspace {
    /// Asks for the PDF of a document that is waited for.
    pub(super) fn choose_document(&mut self, wanted: Wanted, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(chosen) = chosen.await else { return };
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| match chosen {
                Ok(paths) => {
                    if let Some(path) = paths.and_then(|paths| paths.into_iter().next()) {
                        this.keep_document(wanted.asked.of, wanted.asked.name, path, cx);
                    }
                }
                Err(why) => this.flash(format!("Couldn't open the file dialogue: {why}"), cx),
            });
        })
        .detach();
    }

    /// Takes a PDF that was dropped on the window: for what the assistant waits for, or else for the part that is
    /// selected.
    pub(crate) fn take_document(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.has_ask_box() {
            return self.flash(
                "Couldn't open this. Datasheets are for the assistant, which is off here.",
                cx,
            );
        }
        let waiting = self.assistant.documents.waiting();
        let file = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let meant = match &waiting[..] {
            [one] => Some(one),
            all => all.iter().find(|wanted| is_named(&file, wanted)),
        };
        if let Some(meant) = meant {
            let asked = meant.asked.clone();
            return self.keep_document(asked.of, asked.name, path, cx);
        }
        if !waiting.is_empty() {
            return self.flash("Which datasheet is this? Use Choose PDF beside its name.", cx);
        }
        let parts = self.selected_parts();
        let asked = match parts[..] {
            [part] => self.known().document(&self.part_reference(part), None).ok(),
            _ => None,
        };
        match asked {
            Some(asked) => self.keep_document(asked.of, asked.name, path, cx),
            None => self.flash("Select the part this datasheet is for, then drop it again.", cx),
        }
    }

    /// What choosing a file for the first card does, for trying it by hand without a dialogue.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn give_first_document(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let first = self.assistant.documents.waiting().remove(0).asked;
        self.keep_document(first.of, first.name, path, cx);
    }

    pub(super) fn answer_document(&mut self, of: &str, given: Given, window: &mut Window, cx: &mut Context<Self>) {
        self.assistant.documents.answer(of, given);
        self.focus_assistant(window, cx);
        cx.notify();
    }

    /// Keeps a copy of a PDF, and lets the tools that wait for it go on.
    fn keep_document(&mut self, of: String, name: String, path: PathBuf, cx: &mut Context<Self>) {
        let documents = self.assistant.documents.clone();
        let Some(shelf) = documents.shelf.clone() else { return };
        let work = {
            let of = of.clone();
            move || shelf.keep(&of, &path, &AtomicBool::new(false))
        };
        let kept = in_background(work, cx);
        cx.spawn(async move |this, cx| {
            let kept = kept.await.unwrap_or_else(|| Err("Internal error.".to_owned()));
            let _ = this.update(cx, |this, cx| match kept {
                Ok(_) => {
                    documents.answer(&of, Given::Kept);
                    this.flash(format!("Kept as the {name}."), cx);
                }
                Err(why) => this.flash(why, cx),
            });
        })
        .detach();
    }
}

/// Whether a file is called what the document is: by its address, or by the part, of which makers often leave the end
/// out.
fn is_named(file: &str, wanted: &Wanted) -> bool {
    let asked = &wanted.asked;
    let address = asked.address.as_deref().unwrap_or_default().to_lowercase();
    let of_address = address.rsplit('/').next().unwrap_or_default().trim_end_matches(".pdf");
    let part: String = asked
        .name
        .to_lowercase()
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .collect();
    file == of_address || (part.len() >= 5 && file.contains(&part[..5]))
}
