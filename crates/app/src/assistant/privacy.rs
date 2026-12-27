//! Switching the assistant off, keeping one project from it, and letting it use the web for one.

use std::{path::Path, sync::Arc};

use gpui::Context;

use super::{Assistant, documents::Documents};
use crate::{
    design::project_file,
    layout::{Layout, Panel},
    workspace::Workspace,
};

/// Where the project's own file says so.
const PART: &str = "assistant";
const PRIVATE: &str = "private";
const WEB: &str = "web";

impl Workspace {
    /// Off means gone: no panel, and nothing running. All that is left is the command that leads to the page on which it
    /// can be switched on.
    pub(crate) fn switch_assistant(&mut self, cx: &mut Context<Self>) {
        self.settings.assistant = !self.settings.assistant;
        let is_on = self.settings.assistant;
        self.assistant.looked_in = None;
        self.settings.layout.assistant = is_on;
        self.menu_stamp = Default::default();
        self.save_settings_soon(cx);
        self.withdraw_proposal(cx);
        self.forget_assistant(false);
        self.change_layout(cx, |layout| {
            if is_on {
                layout.show(Panel::Assistant, true);
            }
        });
    }

    /// Shows what the assistant is and needs, while it is off. It stays off, and nothing is asked.
    pub(super) fn look_in_on_assistant(&mut self, cx: &mut Context<Self>) {
        let before = self.assistant.looked_in.take().map(|kept| kept.0);
        let before = before.unwrap_or_else(|| self.settings.layout.clone());
        self.settings.layout.assistant = true;
        self.change_layout(cx, |layout| layout.show(Panel::Assistant, true));
        let with = self.settings.layout.clone();
        self.assistant.looked_in = Some(Box::new((before, with)));
    }

    /// The panel was closed without switching the assistant on. Then all is as before, unless the user has arranged
    /// something meanwhile. `was` is the layout just before the panel was closed.
    pub(crate) fn leave_start_page(&mut self, was: &Layout) {
        let layout = &mut self.settings.layout;
        if self.settings.assistant || layout.is_on(Panel::Assistant) {
            return;
        }
        if let Some((before, with)) = self.assistant.looked_in.take().map(|kept| *kept) {
            layout.assistant = false;
            if *was == with {
                *layout = before;
            }
        }
    }

    /// Whether a command is there at all.
    pub(crate) fn has_command(&self, id: &str) -> bool {
        self.settings.assistant || id != "panel-assistant"
    }

    /// Another design is open, or the assistant is switched on or off. A project that is only read again keeps its
    /// conversation.
    pub(crate) fn forget_assistant(&mut self, is_same_project: bool) {
        if is_same_project && self.settings.assistant {
            return;
        }
        self.assistant.stop_working();
        let old = std::mem::take(&mut self.assistant);
        let documents = Documents::default();
        documents.allow_web(self.file.as_deref().is_some_and(may_use_web));
        self.assistant = Assistant {
            account: match self.settings.layout.assistant {
                true => old.account,
                false => Default::default(),
            },
            looked_in: old.looked_in,
            kept: old.kept.next(),
            models: old.models,
            documents: Arc::new(documents),
            is_private: self.file.as_deref().is_some_and(is_private),
            ..Default::default()
        };
    }

    /// Keeps the project from the assistant, or lets it in again. It is written into the project's own file, so that it
    /// holds for everyone who works on it.
    pub(super) fn keep_private(&mut self, private: bool, cx: &mut Context<Self>) {
        if !self.note_in_project(PRIVATE, private, cx) {
            return;
        }
        self.withdraw_proposal(cx);
        if private {
            self.delete_conversations(cx);
        }
        self.forget_assistant(false);
        cx.notify();
    }

    /// Lets the assistant fetch datasheets for this project, or no more. What is under way goes on with it.
    pub(super) fn set_web(&mut self, is_allowed: bool, cx: &mut Context<Self>) {
        if self.note_in_project(WEB, is_allowed, cx) {
            self.assistant.documents.allow_web(is_allowed);
            cx.notify();
        }
    }

    /// Writes a choice into the project's own file. False if that failed, which the user is told.
    fn note_in_project(&mut self, key: &str, is_on: bool, cx: &mut Context<Self>) -> bool {
        let Some(file) = &self.file else { return false };
        let kept = project_file::change_part(&project_file::beside(file), PART, |part| {
            match is_on {
                true => part.insert(key.to_owned(), true.into()),
                false => part.remove(key),
            };
        });
        if let Err(why) = &kept {
            self.flash(why.clone(), cx);
        }
        kept.is_ok()
    }
}

/// A file that can't be read may say so, and then nothing is sent either.
fn is_private(file: &Path) -> bool {
    match project_file::part(&project_file::beside(file), PART) {
        Ok(part) => part.is_some_and(|part| part.get(PRIVATE) == Some(&true.into())),
        Err(_) => true,
    }
}

fn may_use_web(file: &Path) -> bool {
    let part = project_file::part(&project_file::beside(file), PART);
    part.is_ok_and(|part| part.is_some_and(|part| part.get(WEB) == Some(&true.into())))
}
