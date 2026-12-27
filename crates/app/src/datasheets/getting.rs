//! Getting the datasheet of the selected part, adding one by hand, and opening it. Asking for one is the leave to fetch
//! that one, also where the assistant may not use the web.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use ecad_documents::{LINKS, Web, gives_passages, host};
use ecad_nets::{Item, Page};
use gpui::{Context, PathPromptOptions, Window};

use super::Getting;
use crate::{
    assistant::documents::{Asked, Source, of_part},
    background::in_background,
    workspace::{Selection, Workspace},
};

/// How many of the PDFs that a web page links to are offered.
const LINKED: usize = 3;

impl Workspace {
    /// The reference of the one part that is selected, on the board or on a sheet.
    fn datasheet_part(&self) -> Option<String> {
        if let [part] = self.selected_parts()[..] {
            return Some(self.part_reference(part));
        }
        // The board may not have it yet.
        let Selection::Drawn(items) = &self.selection else {
            return None;
        };
        let [(at, Item::Symbol(n))] = items[..] else {
            return None;
        };
        let page = Page::new(&self.design.schematic, at as usize)?;
        let reference = page.reference(page.sheet().symbols.get(n as usize)?);
        (!reference.starts_with('#')).then(|| reference.to_owned())
    }

    /// The datasheet of a part, by what is known of the libraries so far.
    pub(super) fn datasheet_of(&self, reference: &str) -> Option<Asked> {
        of_part(&self.design, self.parts.index(), reference)
    }

    pub(super) fn selected_datasheet(&self) -> Option<Asked> {
        self.datasheet_of(&self.datasheet_part()?)
    }

    /// Why a command about datasheets can't run now.
    pub(crate) fn why_no_datasheet(&self, id: &str) -> Option<String> {
        if !matches!(id, "datasheet" | "adddatasheet") {
            return None;
        }
        let Some(asked) = self.selected_datasheet() else {
            return Some("Select one part first.".to_owned());
        };
        let is_there = asked.address.is_some() || self.assistant.documents.has(&asked.of);
        (id == "datasheet" && !is_there).then(|| "The part names none. Add a PDF.".to_owned())
    }

    /// Opens the datasheet of the selected part, and gets it before if it isn't here.
    pub(crate) fn open_datasheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.selected_datasheet() else { return };
        match self.assistant.documents.has(&asked.of) {
            true => self.show_datasheet(&asked, window, cx),
            false => self.get_datasheet(asked, true, window, cx),
        }
    }

    pub(super) fn show_datasheet(&mut self, asked: &Asked, window: &mut Window, cx: &mut Context<Self>) {
        let source = Source {
            name: asked.name.clone(),
            of: asked.of.clone(),
        };
        self.show_page(source, 1, window, cx);
    }

    /// Fetches a document from its address, and keeps it for its part.
    pub(super) fn get_datasheet(&mut self, asked: Asked, opens: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(address) = asked.address.clone() else { return };
        let is_under_way = matches!(self.datasheets.getting.get(&asked.of), Some(Getting::UnderWay));
        let documents = self.assistant.documents.clone();
        let Some(shelf) = documents.shelf().cloned().filter(|_| !is_under_way) else {
            return;
        };
        self.datasheets.getting.insert(asked.of.clone(), Getting::UnderWay);
        let of = asked.of.clone();
        let fetch = move || {
            let kept = shelf.get(&address, Web::Allowed, &AtomicBool::new(false))?;
            match address == of {
                true => Ok(kept),
                false => shelf.share(&address, &of),
            }
        };
        let fetched = in_background(fetch, cx);
        let edition = self.edition;
        cx.spawn_in(window, async move |this, cx| {
            let fetched = fetched.await.unwrap_or_else(|| Err("Internal error.".to_owned()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.datasheets.getting.remove(&asked.of);
                match fetched {
                    Ok(_) => {
                        documents.is_kept(&asked.of);
                        // The user may be at something else by now.
                        if opens && this.edition == edition && this.overlay.is_none() {
                            this.show_datasheet(&asked, window, cx);
                        }
                    }
                    Err(why) => this.datasheet_failed(asked.of, &why, opens, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn datasheet_failed(&mut self, of: String, why: &str, is_command: bool, cx: &mut Context<Self>) {
        let (why, links) = why.split_once(LINKS).unwrap_or((why, ""));
        let links = links.split_whitespace().filter(|link| host(link).is_some());
        // Whoever pressed the button in Properties reads it there.
        if is_command {
            self.flash(why.trim().to_owned(), cx);
        }
        let failed = Getting::Failed {
            why: why.trim().to_owned(),
            links: links.take(LINKED).map(str::to_owned).collect(),
        };
        self.datasheets.getting.insert(of, failed);
    }

    /// Asks for a PDF to keep as the datasheet of the selected part.
    pub(crate) fn add_datasheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(asked) = self.selected_datasheet() {
            self.choose_document(asked, window, cx);
        }
    }

    /// Asks for the PDF of a document.
    pub(crate) fn choose_document(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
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
                        this.keep_document(asked, path, cx);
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
        match self.waiting_document(&path) {
            Ok(Some(asked)) => return self.keep_document(asked, path, cx),
            Ok(None) => {}
            Err(why) => return self.flash(why, cx),
        }
        match self.selected_datasheet() {
            Some(asked) => self.keep_document(asked, path, cx),
            None => self.flash("Select the part this datasheet is for, then drop it again.", cx),
        }
    }

    /// Keeps a copy of a PDF, and lets the assistant's tools that wait for it go on.
    pub(crate) fn keep_document(&mut self, asked: Asked, path: PathBuf, cx: &mut Context<Self>) {
        let documents = self.assistant.documents.clone();
        let Some(shelf) = documents.shelf().cloned() else {
            return self.flash("There's no folder on this computer to keep datasheets in.", cx);
        };
        let work = {
            let (asked, documents) = (asked.clone(), documents.clone());
            move || {
                shelf.keep(&asked.of, &path, &AtomicBool::new(false))?;
                Ok(documents.names_its_part(&asked))
            }
        };
        let kept = in_background(work, cx);
        cx.spawn(async move |this, cx| {
            let kept = kept.await.unwrap_or_else(|| Err("Internal error.".to_owned()));
            let _ = this.update(cx, |this, cx| match kept {
                Ok(is_right) => {
                    this.datasheets.getting.remove(&asked.of);
                    documents.is_kept(&asked.of);
                    let doubt = match is_right {
                        true => "",
                        false => " Its first pages don't name the part, so check that it's the right one.",
                    };
                    this.flash(format!("Kept as the {}.{doubt}", asked.name), cx);
                }
                Err(why) => this.flash(why, cx),
            });
        })
        .detach();
    }

    /// Looks for the datasheet of a part in the browser.
    pub(super) fn search_web_for(&self, part: &str, cx: &mut Context<Self>) {
        cx.open_url(&search_address(part));
    }
}

/// Whether words can be asked of the maker's own server, as the document itself can't be had by a program.
pub(super) fn is_in_passages(asked: &Asked) -> bool {
    asked.part().is_some() && asked.address.as_deref().is_some_and(gives_passages)
}

fn search_address(part: &str) -> String {
    let asked: String = format!("{part} datasheet pdf")
        .bytes()
        .map(|byte| match byte {
            b' ' => "+".to_owned(),
            byte if byte.is_ascii_alphanumeric() || b"-._".contains(&byte) => char::from(byte).to_string(),
            byte => format!("%{byte:02X}"),
        })
        .collect();
    format!("https://www.google.com/search?q={asked}")
}

#[cfg(test)]
mod tests {
    use super::search_address;

    #[test]
    fn a_part_is_looked_for_by_its_name_alone() {
        let address = search_address("AP2112K-3.3 & Ω");
        assert_eq!(
            address,
            "https://www.google.com/search?q=AP2112K-3.3+%26+%CE%A9+datasheet+pdf"
        );
    }
}
