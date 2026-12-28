//! Keeping conversations on this computer, outside the project's folder, so that they can be gone on with another day.
//! Nothing is kept of a project that is private.
//!
//! - `file`: one conversation on disk, and which there are
//! - `view`: the list of them on the start page

mod file;
#[cfg(test)]
mod tests;
mod view;

use std::path::{Path, PathBuf};

use ecad_assist::{Kind, Log, Session, find, forget, new_id};
use gpui::{AppContext, Context, Task, Window};

use crate::{VERSION, design::project_file, settings, workspace::Workspace};
use file::{Entry, Kept};

/// Where the conversation on show is kept, and which others there are.
pub(super) struct Keeping {
    /// The folder with all of them. Without one none are kept.
    pub root: Option<PathBuf>,
    /// The log of what is done in them. It is only written if the user wants one.
    pub log: Option<PathBuf>,
    /// The folder of the one on show.
    folder: Option<PathBuf>,
    /// What the agent knows it by, once it has been started for it. One that keeps no copy has none.
    session: Option<String>,
    /// The stamp it had when it was written last.
    written: (u64, usize, bool),
    writing: Option<Task<()>>,
    /// The others about the open project, the newest first. `None` until they are read.
    list: Option<Vec<Entry>>,
    listing: Option<Task<()>>,
    lists_all: bool,
    /// The one that is about to be deleted, if the user agrees.
    deleting: Option<PathBuf>,
}

impl Keeping {
    pub(super) fn new(root: Option<PathBuf>) -> Self {
        Self {
            root,
            log: None,
            folder: None,
            session: None,
            written: (0, 0, false),
            writing: None,
            list: None,
            listing: None,
            lists_all: false,
            deleting: None,
        }
    }

    /// For another conversation in the same place. What is being written still is.
    pub(super) fn next(self) -> Self {
        Self {
            writing: self.writing,
            log: self.log,
            ..Self::new(self.root)
        }
    }

    /// The agent is started with this. It goes on with what it has of the conversation, if it was there for it.
    pub(super) fn session(&mut self, kind: Kind) -> Option<Session> {
        if !kind.keeps_conversations() {
            return None;
        }
        let folder = self.folder()?;
        // Without the folder it can still answer, and only forgets.
        std::fs::create_dir_all(&folder).ok()?;
        let is_old = self.session.is_some();
        let id = self.session.get_or_insert_with(new_id).clone();
        Some(Session { folder, id, is_old })
    }

    /// The folder of the one on show, which needn't be there yet.
    fn folder(&mut self) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        Some(self.folder.get_or_insert_with(|| root.join(new_id())).clone())
    }

    /// Whether the agent was there for what has been said, so that it needn't be told again.
    pub(super) fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// The agent has nothing of it any more. The next start is a new one.
    pub(super) fn lose_session(&mut self) {
        self.session = None;
    }
}

impl Default for Keeping {
    fn default() -> Self {
        // Tests keep nothing among the user's own, unless they are told where.
        let may_keep = !cfg!(test) || std::env::var_os("ECAD_SETTINGS").is_some();
        Self {
            log: settings::assistant_log().filter(|_| may_keep),
            ..Self::new(settings::conversations().filter(|_| may_keep))
        }
    }
}

impl Workspace {
    /// Writes the conversation as it is now, if something has come or ended since. An answer that is still being given
    /// is kept as far as it goes, for when the program ends in the middle of it.
    pub(super) fn keep_conversation(&mut self, cx: &mut Context<Self>) {
        let (Some(project), talk) = (self.known_as(), &self.assistant.talk) else {
            return;
        };
        let kept = &mut self.assistant.kept;
        let stamp = talk.stamp();
        if stamp == kept.written || self.assistant.is_private {
            return;
        }
        let Some(folder) = kept.folder() else { return };
        let Some(mut file) = Kept::of(talk, project, kept.session.clone(), cx.background_executor().now()) else {
            return;
        };
        file.sources = self.assistant.documents.sources();
        kept.written = stamp;
        let before = kept.writing.take();
        kept.writing = Some(cx.spawn(async move |this, cx| {
            // One after the other, as they write the same file.
            if let Some(before) = before {
                before.await;
            }
            let done = cx.background_spawn(async move { file.write(&folder) }).await;
            if let Err(why) = done {
                let words = format!("Couldn't keep the conversation: {why}");
                let _ = this.update(cx, |this, cx| this.flash(words, cx));
            }
        }));
    }

    /// The log for the conversation on show, if the user wants one. `trouble` is told if it can't be written.
    pub(super) fn log(&mut self, trouble: impl FnOnce(String) + Send + 'static) -> Option<Log> {
        let project = self.known_as()?;
        let is_wanted = self.settings.assistant_log && !self.assistant.is_private;
        let kept = &mut self.assistant.kept;
        let file = kept.log.clone().filter(|_| is_wanted)?;
        let conversation = logged_as(&kept.folder()?)?;
        Some(Log::open(file, conversation, &project, VERSION, trouble))
    }

    /// Finds out which conversations there are about the open project.
    pub(super) fn list_conversations(&mut self, cx: &mut Context<Self>) {
        let kept = &mut self.assistant.kept;
        let is_known = kept.list.is_some() || kept.listing.is_some();
        let (false, Some(root)) = (is_known, kept.root.clone()) else {
            return;
        };
        let Some(project) = self.known_as() else { return };
        // What is being written belongs to the list as well.
        let written = self.assistant.kept.writing.take();
        self.assistant.kept.listing = Some(cx.spawn(async move |this, cx| {
            if let Some(written) = written {
                written.await;
            }
            let found = cx.background_spawn(async move { file::list(&root, &project) }).await;
            let _ = this.update(cx, |this, cx| {
                let kept = &mut this.assistant.kept;
                (kept.list, kept.listing) = (Some(found), None);
                cx.notify();
            });
        }));
    }

    /// Shows one that was kept, to go on with it.
    fn open_conversation(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kept) = Kept::read(&folder) else {
            return self.flash("Couldn't read this conversation.", cx);
        };
        let now = cx.background_executor().now();
        self.stop_watching(cx);
        self.forget_assistant(false);
        self.renew_known();
        let assistant = &mut self.assistant;
        assistant.kept.session.clone_from(&kept.session);
        assistant.kept.folder = Some(folder);
        assistant.documents.bring_back(kept.sources.clone());
        assistant.talk = kept.into_talk(now);
        assistant.read_names();
        assistant.kept.written = assistant.talk.stamp();
        let scroll = self.scroll("assistant");
        self.assistant.following.begin(&scroll);
        self.focus_assistant(window, cx);
        cx.notify();
    }

    /// Deletes one, here and at the agent.
    fn delete_conversation(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if let Some(list) = &mut self.assistant.kept.list {
            list.retain(|entry| entry.folder != folder);
        }
        self.assistant.kept.deleting = None;
        self.delete_folders(move || vec![folder], cx);
        cx.notify();
    }

    /// Deletes all that is kept about the open project.
    pub(super) fn delete_conversations(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(project)) = (self.assistant.kept.root.clone(), self.known_as()) else {
            return;
        };
        self.assistant.agent = None;
        let all = move || {
            file::list(&root, &project)
                .into_iter()
                .map(|entry| entry.folder)
                .collect()
        };
        self.delete_folders(all, cx);
    }

    fn delete_folders(&mut self, which: impl FnOnce() -> Vec<PathBuf> + Send + 'static, cx: &mut Context<Self>) {
        // Whichever agent is chosen now, only this one keeps copies.
        let keeper = Kind::Claude;
        let chosen = self.assistant.account.program().cloned();
        let is_chosen = self.agent_kind() == keeper;
        let written = self.assistant.kept.writing.take();
        let log = self.assistant.kept.log.clone();
        let delete = async move {
            let program = if is_chosen { chosen } else { find(keeper) };
            let mut trouble = None;
            let folders = which();
            // Also if none is written any more, as there may be one from before.
            let logged: Vec<String> = folders.iter().filter_map(|folder| logged_as(folder)).collect();
            if let Some(Err(why)) = log.map(|log| Log::forget(&log, &logged)) {
                trouble = Some(format!("Couldn't delete the conversation from the log: {why}"));
            }
            for folder in folders {
                // Its copy goes by the name of the folder, so it goes first.
                if let Some(Err(why)) = program.as_ref().map(|program| forget(keeper, program, &folder)) {
                    trouble = Some(why);
                }
                if let Err(why) = file::delete(&folder) {
                    trouble = Some(format!("Couldn't delete the conversation: {why}"));
                }
            }
            trouble
        };
        cx.spawn(async move |this, cx| {
            // What is still being written would be back afterwards.
            if let Some(written) = written {
                written.await;
            }
            if let Some(why) = cx.background_spawn(delete).await {
                let _ = this.update(cx, |this, cx| this.flash(why, cx));
            }
        })
        .detach();
    }

    /// Whether some are kept about the open project.
    pub(super) fn has_conversations(&self) -> bool {
        self.assistant.kept.list.as_ref().is_some_and(|list| !list.is_empty())
    }

    /// What the open project is known by here, whichever of its files was opened.
    fn known_as(&self) -> Option<PathBuf> {
        self.file.as_deref().map(project_file::beside)
    }
}

/// What the log calls the conversation that is kept in this folder.
fn logged_as(folder: &Path) -> Option<String> {
    Some(folder.file_name()?.to_str()?.to_owned())
}
