//! Datasheets for the assistant: which one it means, getting it, and asking the user where that takes them.
//!
//! The tool that reads a document waits on another thread until it is there. This is what both sides share.
//!
//! - `asked`: which document is meant by a part, a symbol or an address
//! - `getting`: the side of the tool: what is kept, then the web if it is allowed, then the user
//! - `giving`: the side of the user: allowing the web, and giving a PDF
//! - `card`: what the panel shows while a document is waited for
//! - `page`: a page of a document in a window, for the sources that an answer names

mod asked;
mod card;
mod getting;
mod giving;
mod page;
#[cfg(test)]
pub(super) mod tests;

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ecad_documents::{Document, Shelf};
use serde::{Deserialize, Serialize};

use crate::settings;
pub(crate) use asked::{Asked, of_part, wants_datasheet};
use getting::Wanted;
pub(crate) use page::PageShown;

/// A document that has been read, as an answer names it: "TPS54202 datasheet".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Source {
    pub name: String,
    /// The address or name it is kept under.
    pub of: String,
}

/// So long the user is waited for, as an answer mustn't stand still for good when nobody is there.
const PATIENCE: Duration = Duration::from_secs(120);

/// The documents of one conversation.
pub(super) struct Documents {
    /// `None` if there is no place for them.
    shelf: Option<Shelf>,
    inside: Mutex<Inside>,
    /// The user has answered something.
    answered: Condvar,
    /// How long the user is waited for.
    pub(super) patience: Duration,
}

#[derive(Default)]
struct Inside {
    is_web_allowed: bool,
    /// What a tool waits for.
    wanted: Vec<Wanted>,
    /// What the user has none of, until the next question.
    declined: Vec<String>,
    /// The agent can search the web by itself.
    can_search: bool,
    /// What the agent was told to search for, each once, before the user is asked.
    searched: Vec<String>,
    /// The addresses that a search gave, or a page that was fetched. None of them was made up to carry something away.
    found: HashSet<String>,
    /// What each document that was read is kept under.
    read: HashSet<String>,
    /// The user left a question unanswered, so nothing more is waited for until the next one of theirs.
    is_away: bool,
    sources: Vec<Source>,
    /// Those that were read last, as opening one takes a while.
    open: Vec<(PathBuf, Document)>,
    /// Goes up with each change to what is waited for.
    changes: u64,
}

impl Documents {
    pub(super) fn new(shelf: Option<Shelf>, is_web_allowed: bool) -> Self {
        Self {
            shelf,
            inside: Mutex::new(Inside {
                is_web_allowed,
                ..Default::default()
            }),
            answered: Condvar::new(),
            patience: PATIENCE,
        }
    }

    /// Those of a trial, for which the web is allowed, with nobody there to give any.
    #[cfg(test)]
    pub(super) fn alone(folder: PathBuf) -> Self {
        Self {
            patience: Duration::ZERO,
            ..Self::new(Some(Shelf::new(folder)), true)
        }
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_web_allowed(&self) -> bool {
        self.inside().is_web_allowed
    }

    /// Whether a document is here for what it is kept under.
    pub(crate) fn has(&self, of: &str) -> bool {
        self.shelf.as_ref().is_some_and(|shelf| shelf.has(of))
    }

    /// Notes that a document is read. Gives what an answer calls it, and whether it is the first time.
    pub(super) fn note(&self, asked: &Asked) -> (String, bool) {
        let mut inside = self.inside();
        inside.read.insert(asked.of.clone());
        if let Some(source) = inside.sources.iter().find(|source| source.of == asked.of) {
            return (source.name.clone(), false);
        }
        // Another one of the same name is told apart by what it is kept under.
        let is_taken = inside.sources.iter().any(|source| source.name == asked.name);
        let name = match is_taken {
            true => format!("{} ({})", asked.name, asked.of),
            false => asked.name.clone(),
        };
        inside.sources.push(Source {
            name: name.clone(),
            of: asked.of.clone(),
        });
        (name, true)
    }

    pub(super) fn sources(&self) -> Vec<Source> {
        self.inside().sources.clone()
    }

    /// Notes that passages about a part were read, in place of its own document.
    pub(super) fn note_passages(&self, asked: &Asked) {
        self.inside().read.insert(asked.of.clone());
    }

    /// Whether the document of a part was read in this conversation.
    pub(super) fn is_read(&self, of: &str) -> bool {
        self.inside().read.contains(of)
    }

    /// The documents of a conversation that was kept.
    pub(super) fn bring_back(&self, sources: Vec<Source>) {
        let mut inside = self.inside();
        inside.read = sources.iter().map(|source| source.of.clone()).collect();
        inside.sources = sources;
    }

    /// The agent is started with a search of its own, or without one.
    pub(super) fn let_search(&self, can_search: bool) {
        self.inside().can_search = can_search;
    }

    /// Notes the addresses that a search of the web gave.
    pub(super) fn found(&self, addresses: impl IntoIterator<Item = String>) {
        self.inside().found.extend(addresses);
    }

    fn was_found(&self, address: &str) -> bool {
        self.inside().found.contains(address)
    }
}

impl Default for Documents {
    fn default() -> Self {
        // Tests keep nothing among the user's own, unless they are told where.
        let may_keep = !cfg!(test) || std::env::var_os("ECAD_SETTINGS").is_some();
        Self::new(settings::documents().filter(|_| may_keep).map(Shelf::new), false)
    }
}
