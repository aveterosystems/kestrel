//! What comes of typing in a box of the title block or the page.

use ecad_edit::PageSetting;
use ecad_nets::Paper;
use gpui::{Context, Window};

use super::{PageBox, PageOf};
use crate::{editing::amount, workspace::Workspace};

impl Workspace {
    /// The design a page is in goes up with every change of it.
    pub(super) fn revision_of(&self, page: PageOf) -> u64 {
        match page {
            PageOf::Board => self.editing.revision,
            PageOf::Sheet(_) => self.drafting.revision,
        }
    }

    pub(super) fn page_entered(&mut self, key: PageBox, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.title_block.boxes.typed(&key, cx) else {
            return;
        };
        let (page, revision) = about;
        if words == shown.trim() || revision != self.revision_of(page) {
            return self.title_block.boxes.fill(&key, shown, about, window, cx);
        }
        let done = self
            .page_setting(page, key, &words)
            .and_then(|to| self.set_page(page, to, cx));
        match done {
            Ok(()) => {
                let now = (page, self.revision_of(page));
                self.title_block.boxes.fill(&key, words, now, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", key.name()), cx);
                self.title_block.boxes.fill(&key, shown, about, window, cx);
            }
            Err(why) => self.title_block.boxes.refuse(&key, why),
        }
        cx.notify();
    }

    fn page_setting(&self, page: PageOf, key: PageBox, words: &str) -> Result<PageSetting, String> {
        if let PageBox::Line(line) = key {
            return Ok(PageSetting::Line(line, words.into()));
        }
        let title = self.title_of(page).ok_or("That sheet is gone.")?;
        let (width, height) = Paper::read(&title.paper).size();
        let side = amount::length(words, self.unit())?;
        let (width, height) = if key == PageBox::Width {
            (side, height)
        } else {
            (width, side)
        };
        Ok(PageSetting::Paper(Paper::Custom { width, height }))
    }

    /// What was chosen from a list or by a button.
    pub(super) fn put_on_page(&mut self, page: PageOf, to: PageSetting, cx: &mut Context<Self>) {
        if let Err(why) = self.set_page(page, to, cx) {
            self.flash(why, cx);
        }
    }
}
