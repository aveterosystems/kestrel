//! Switching the assistant off, and keeping one project from it.

use std::path::Path;

use gpui::Context;

use super::Assistant;
use crate::{design::project_file, layout::Panel, workspace::Workspace};

/// Where the project's own file says so.
const PART: &str = "assistant";
const PRIVATE: &str = "private";

impl Workspace {
    /// Off means gone: no panel, no commands, and nothing running.
    pub(crate) fn switch_assistant(&mut self, cx: &mut Context<Self>) {
        self.settings.assistant = !self.settings.assistant;
        let is_on = self.settings.assistant;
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

    /// Whether a command is there at all.
    pub(crate) fn has_command(&self, id: &str) -> bool {
        self.settings.assistant || !matches!(id, "ask" | "panel-assistant")
    }

    /// Another design is open, or the assistant is switched off. A project that is only read again keeps its
    /// conversation.
    pub(crate) fn forget_assistant(&mut self, is_same_project: bool) {
        if is_same_project && self.settings.assistant {
            return;
        }
        self.assistant.stop_working();
        let account = std::mem::take(&mut self.assistant.account);
        self.assistant = Assistant {
            account: if self.settings.assistant {
                account
            } else {
                Default::default()
            },
            is_private: self.file.as_deref().is_some_and(is_private),
            ..Default::default()
        };
    }

    /// Keeps the project from the assistant, or lets it in again. It is written into the project's own file, so that it
    /// holds for everyone who works on it.
    pub(super) fn keep_private(&mut self, private: bool, cx: &mut Context<Self>) {
        let Some(file) = &self.file else { return };
        let kept = project_file::change_part(&project_file::beside(file), PART, |part| {
            match private {
                true => part.insert(PRIVATE.to_owned(), true.into()),
                false => part.remove(PRIVATE),
            };
        });
        if let Err(why) = kept {
            return self.flash(why, cx);
        }
        self.withdraw_proposal(cx);
        self.forget_assistant(false);
        cx.notify();
    }
}

/// A file that can't be read may say so, and then nothing is sent either.
fn is_private(file: &Path) -> bool {
    match project_file::part(&project_file::beside(file), PART) {
        Ok(part) => part.is_some_and(|part| part.get(PRIVATE) == Some(&true.into())),
        Err(_) => true,
    }
}
