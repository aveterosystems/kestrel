//! Getting a document for the tool that reads it: the one that is kept, or from the web, or from the user. It waits for
//! the user, but not for ever.

use std::{
    path::Path,
    sync::{
        PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use ecad_documents::{Document, LINKS, Web};

use super::{Asked, Documents};

/// How often is looked whether the answer was stopped.
const BEAT: Duration = Duration::from_millis(100);
/// How many documents stay open.
const OPEN: usize = 4;

/// Why the user is needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Why {
    WebOff,
    NoAddress,
    /// The address is neither in the design nor a maker's.
    Unusual,
    /// What came instead, in words.
    Refused(String),
}

/// What the user made of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Given {
    /// The web is allowed for the project.
    WebAllowed,
    /// This address may be asked, or asked again.
    Fetch,
    /// The PDF is kept.
    Kept,
    /// There is none.
    Nothing,
    /// The user has written something instead.
    Message,
}

/// A document that a tool waits for.
#[derive(Clone, Debug)]
pub(super) struct Wanted {
    id: u64,
    pub asked: Asked,
    pub why: Why,
    pub given: Option<Given>,
}

impl Documents {
    /// The document, once it is there. The error says why it isn't, for the agent.
    pub(in crate::assistant) fn get(&self, asked: &Asked, stop: &AtomicBool) -> Result<Document, String> {
        let shelf = self.shelf.as_ref();
        let shelf = shelf.ok_or("There's no folder on this computer to keep documents in.")?;
        if self.inside().declined.contains(&asked.of) {
            return Err(without(asked, "The user has none to give."));
        }
        let (mut may_fetch, mut refused) = (asked.is_usual, None);
        loop {
            if let Some(kept) = shelf.kept(&asked.of) {
                match self.opened(&kept.path, stop) {
                    Ok(document) => return Ok(document),
                    Err(why) => refused = Some(why),
                }
            }
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".to_owned());
            }
            let why = match (&asked.address, refused.take()) {
                (_, Some(why)) => Why::Refused(why),
                (None, None) => Why::NoAddress,
                (Some(_), None) if !self.is_web_allowed() => Why::WebOff,
                (Some(_), None) if !may_fetch => Why::Unusual,
                (Some(address), None) => match shelf.get(address, Web::Allowed, stop) {
                    Ok(_) => continue,
                    // The agent can go on by itself from a page that links to the PDF.
                    Err(why) if why.contains(LINKS) => return Err(why),
                    Err(why) => Why::Refused(why),
                },
            };
            match self.ask_user(asked, why, stop)? {
                Given::Nothing => return Err(without(asked, "The user has none to give.")),
                Given::Message => return Err("The user has sent a message instead. Go by that.".to_owned()),
                Given::Fetch => may_fetch = true,
                Given::WebAllowed | Given::Kept => {}
            }
        }
    }

    /// Has the panel ask the user, and waits for what they say.
    fn ask_user(&self, asked: &Asked, why: Why, stop: &AtomicBool) -> Result<Given, String> {
        let mut inside = self.inside();
        inside.changes += 1;
        let id = inside.changes;
        inside.wanted.push(Wanted {
            id,
            asked: asked.clone(),
            why,
            given: None,
        });
        let end = Instant::now() + self.patience;
        let given = loop {
            let own = inside.wanted.iter().find(|wanted| wanted.id == id);
            let given = own.and_then(|wanted| wanted.given);
            inside.is_away |= given.is_none() && Instant::now() >= end;
            if given.is_some() || inside.is_away || stop.load(Ordering::Relaxed) {
                break given;
            }
            let waited = self.answered.wait_timeout(inside, BEAT);
            inside = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        inside.wanted.retain(|wanted| wanted.id != id);
        inside.changes += 1;
        given.ok_or_else(|| match stop.load(Ordering::Relaxed) {
            true => "Stopped.".to_owned(),
            false => without(asked, "The user was asked for it and hasn't answered."),
        })
    }

    /// Opens a document that is kept.
    pub(super) fn opened(&self, path: &Path, stop: &AtomicBool) -> Result<Document, String> {
        let is_it = |(open, _): &&(_, _)| *open == *path;
        if let Some((_, document)) = self.inside().open.iter().find(is_it) {
            return Ok(document.clone());
        }
        let document = Document::open(path, stop)?;
        let open = &mut self.inside().open;
        open.push((path.to_owned(), document.clone()));
        if open.len() > OPEN {
            open.remove(0);
        }
        Ok(document)
    }

    /// The user has sent a message. A tool that waits goes on, so that the agent reads it, and what the user had none of
    /// may be asked for again.
    pub(in crate::assistant) fn begin(&self) {
        let mut inside = self.inside();
        inside.declined.clear();
        inside.is_away = false;
        let waiting = inside.wanted.iter_mut().filter(|wanted| wanted.given.is_none());
        waiting.for_each(|wanted| wanted.given = Some(Given::Message));
        inside.changes += 1;
        self.answered.notify_all();
    }

    /// What is waited for, each document once.
    pub(super) fn waiting(&self) -> Vec<Wanted> {
        let inside = self.inside();
        let mut all: Vec<Wanted> = vec![];
        for wanted in inside.wanted.iter().filter(|wanted| wanted.given.is_none()) {
            if all.iter().all(|other| other.asked.of != wanted.asked.of) {
                all.push(wanted.clone());
            }
        }
        all
    }

    pub(in crate::assistant) fn is_waiting(&self) -> bool {
        self.inside().wanted.iter().any(|wanted| wanted.given.is_none())
    }

    /// Goes up with each change to what is waited for.
    pub(in crate::assistant) fn changes(&self) -> u64 {
        self.inside().changes
    }

    /// Tells all tools that wait for a document what the user made of it.
    pub(super) fn answer(&self, of: &str, given: Given) {
        let mut inside = self.inside();
        if given == Given::Nothing {
            inside.declined.push(of.to_owned());
        }
        let all = inside.wanted.iter_mut().filter(|wanted| wanted.asked.of == of);
        all.for_each(|wanted| wanted.given = Some(given));
        inside.changes += 1;
        self.answered.notify_all();
    }

    /// Lets the web be used, or no more.
    pub(in crate::assistant) fn allow_web(&self, is_allowed: bool) {
        let mut inside = self.inside();
        inside.is_web_allowed = is_allowed;
        if is_allowed {
            let all = inside.wanted.iter_mut().filter(|wanted| wanted.why == Why::WebOff);
            all.for_each(|wanted| wanted.given = Some(Given::WebAllowed));
        }
        inside.changes += 1;
        self.answered.notify_all();
    }
}

fn without(asked: &Asked, why: &str) -> String {
    format!(
        "No {}. {why} Go on without it, and say at the end that it is missing and which values are from memory.",
        asked.name
    )
}
