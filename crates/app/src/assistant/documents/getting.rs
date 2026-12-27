//! Getting a document for the tool that reads it: the one that is kept, or from the web, or from the user. Before the
//! user is asked, the agent has a look on the web itself. The tool waits for the user, but not for ever.

use std::{
    path::Path,
    sync::{
        PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use ecad_documents::{Document, Kept, LINKS, Shelf, Web, host};

use super::{Asked, Documents};

/// How often is looked whether the answer was stopped.
const BEAT: Duration = Duration::from_millis(100);
/// How many documents stay open.
const OPEN: usize = 4;

/// What the agent does when an address gives nothing.
const ANOTHER: &str = "If none gives it, call this without an address, and the user is asked for the PDF.";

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
        let (mut may_fetch, mut refused) = (asked.is_usual, None);
        loop {
            // Another address takes the place of what the web gave before, which may have been the wrong document. One that
            // the user gave stays.
            let gives_way = |kept: &Kept| {
                let address = asked.address.as_deref().filter(|_| asked.is_elsewhere());
                let can_get = |address| shelf.has(address) || (self.is_web_allowed() && may_fetch);
                kept.address != asked.of && address.is_some_and(can_get)
            };
            if let Some(kept) = shelf.kept(&asked.of).filter(|kept| !gives_way(kept)) {
                match self.opened(&kept.path, stop) {
                    Ok(document) => return Ok(document),
                    Err(why) => refused = Some(why),
                }
            }
            if self.inside().declined.contains(&asked.of) {
                return Err(without(asked, "The user has none to give."));
            }
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".to_owned());
            }
            let why = match (&asked.address, refused.take()) {
                (_, Some(why)) => Why::Refused(why),
                (None, None) => Why::NoAddress,
                (Some(address), None) if !self.is_web_allowed() && !shelf.has(address) => Why::WebOff,
                (Some(address), None) if !may_fetch && !shelf.has(address) => Why::Unusual,
                (Some(address), None) => match self.fetch(shelf, asked, address, stop) {
                    Ok(Some(elsewhere)) => return Ok(elsewhere),
                    Ok(None) => continue,
                    // The agent can go on by itself from a page that links to the PDF.
                    Err(why) if why.contains(LINKS) => {
                        self.found(
                            why.split_whitespace()
                                .filter(|word| host(word).is_some())
                                .map(str::to_owned),
                        );
                        return Err(why);
                    }
                    Err(why) if asked.is_elsewhere() => return Err(format!("{why} {ANOTHER}")),
                    Err(why) => Why::Refused(why),
                },
            };
            if let Some(advice) = self.search_first(asked, &why) {
                return Err(advice);
            }
            match self.ask_user(asked, why, stop)? {
                Given::Nothing => return Err(without(asked, "The user has none to give.")),
                Given::Message => return Err("The user has sent a message instead. Go by that.".to_owned()),
                Given::Fetch => may_fetch = true,
                Given::WebAllowed | Given::Kept => {}
            }
        }
    }

    /// Gets a document from the web. One from another address than the part names is given at once, and kept for the part
    /// as well if it names it.
    fn fetch(
        &self,
        shelf: &Shelf,
        asked: &Asked,
        address: &str,
        stop: &AtomicBool,
    ) -> Result<Option<Document>, String> {
        let web = if self.is_web_allowed() { Web::Allowed } else { Web::Off };
        let kept = shelf.get(address, web, stop)?;
        self.inside().changes += 1;
        if !asked.is_elsewhere() {
            return Ok(None);
        }
        let document = self.opened(&kept.path, stop)?;
        if asked
            .part()
            .is_none_or(|part| document.names(part, stop) != Some(false))
        {
            shelf.share(address, &asked.of)?;
        }
        Ok(Some(document))
    }

    /// What the agent can do about a document before the user is asked: once for each, and only if it can search.
    fn search_first(&self, asked: &Asked, why: &Why) -> Option<String> {
        let why = match why {
            Why::NoAddress => "Its symbol names no web address.",
            Why::Refused(why) => why,
            Why::WebOff | Why::Unusual => return None,
        };
        let mut inside = self.inside();
        if !inside.can_search || !inside.is_web_allowed || inside.searched.contains(&asked.of) {
            return None;
        }
        inside.searched.push(asked.of.clone());
        Some(format!(
            "No {} yet. {why} Now search the web for it, then call this again with the same `of` and the `address` that \
             you found: the maker's own first, then a distributor's copy, but not farnell.com, whose terms forbid programs. {ANOTHER}",
            asked.name
        ))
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
        inside.searched.clear();
        inside.is_away = false;
        let waiting = inside.wanted.iter_mut().filter(|wanted| wanted.given.is_none());
        waiting.for_each(|wanted| wanted.given = Some(Given::Message));
        inside.changes += 1;
        self.answered.notify_all();
    }

    /// The user has answered a question, so they are here. What they had none of may be asked for again, as the answer can
    /// be that they have it after all.
    pub(in crate::assistant) fn is_here(&self) {
        let mut inside = self.inside();
        inside.declined.clear();
        inside.is_away = false;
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

    /// Goes up with each change to what is waited for or is here.
    pub(crate) fn changes(&self) -> u64 {
        self.inside().changes
    }

    /// Tells all tools that wait for a document what the user made of it.
    pub(super) fn answer(&self, of: &str, given: Given) {
        let mut inside = self.inside();
        match given {
            Given::Nothing => inside.declined.push(of.to_owned()),
            Given::Kept => inside.declined.retain(|declined| declined != of),
            _ => {}
        }
        let all = inside.wanted.iter_mut().filter(|wanted| wanted.asked.of == of);
        all.for_each(|wanted| wanted.given = Some(given));
        inside.changes += 1;
        self.answered.notify_all();
    }

    /// The user has a document after all, whichever way it came.
    pub(crate) fn is_kept(&self, of: &str) {
        self.answer(of, Given::Kept);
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
        "No {}. {why} Don't fill its values in from memory. If the user didn't name the part and another does the same \
         job with a datasheet that can be read, take that one and say why. Else ask now with ask_user, before you choose \
         any value: say which datasheet is missing and what hangs on it, and offer to add the PDF, to give the figures, \
         or another part. If they have the PDF, call this again.",
        asked.name
    )
}
