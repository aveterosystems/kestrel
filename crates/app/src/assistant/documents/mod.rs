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
    path::PathBuf,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ecad_documents::{Document, Shelf};
use serde::{Deserialize, Serialize};

use crate::settings;
pub(super) use asked::Asked;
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

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_web_allowed(&self) -> bool {
        self.inside().is_web_allowed
    }

    /// Notes that a document is read. Gives what an answer calls it, and whether it is the first time.
    pub(super) fn note(&self, asked: &Asked) -> (String, bool) {
        let mut inside = self.inside();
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

    /// The documents of a conversation that was kept.
    pub(super) fn bring_back(&self, sources: Vec<Source>) {
        self.inside().sources = sources;
    }
}

impl Default for Documents {
    fn default() -> Self {
        // Tests keep nothing among the user's own, unless they are told where.
        let may_keep = !cfg!(test) || std::env::var_os("ECAD_SETTINGS").is_some();
        Self::new(settings::documents().filter(|_| may_keep).map(Shelf::new), false)
    }
}
