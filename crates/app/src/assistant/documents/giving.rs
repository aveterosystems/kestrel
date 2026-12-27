//! What the user makes of a document that is asked for: which one a dropped PDF is for, and having none.

use std::path::Path;

use gpui::{Context, Window};

use super::{
    Asked,
    getting::{Given, Wanted},
};
use crate::workspace::Workspace;

impl Workspace {
    /// The document that the assistant waits for and a file is meant as. `None` if it waits for nothing. The error asks
    /// the user which one it is.
    pub(crate) fn waiting_document(&self, file: &Path) -> Result<Option<Asked>, &'static str> {
        let waiting = self.assistant.documents.waiting();
        let file = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let meant = match &waiting[..] {
            [] => return Ok(None),
            [one] => Some(one),
            all => all.iter().find(|wanted| is_named(&file, wanted)),
        };
        let meant = meant.ok_or("Which datasheet is this? Use Choose PDF beside its name.")?;
        Ok(Some(meant.asked.clone()))
    }

    /// What choosing a file for the first card does, or for the selected part if there is none, for trying it by hand
    /// without a dialogue.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn give_first_document(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        match self.assistant.documents.waiting().into_iter().next() {
            Some(first) => self.keep_document(first.asked, path, cx),
            None => self.take_document(path, cx),
        }
    }

    pub(super) fn answer_document(&mut self, of: &str, given: Given, window: &mut Window, cx: &mut Context<Self>) {
        self.assistant.documents.answer(of, given);
        self.focus_assistant(window, cx);
        cx.notify();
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
