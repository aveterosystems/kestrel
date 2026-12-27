//! Getting a document from the web, if the caller allows it, and keeping it.
//!
//! We say plainly that we are a program. A maker that gives its documents to browsers only is not tricked: the user
//! gets the file and drops it in. Neither is one asked whose `robots.txt` or terms want no programs.
//!
//! - `address`: which addresses are asked; `robots`: what a server asks of programs
//! - `makers`: makers that are known to refuse programs, and those that gave their documents new addresses
//! - `answer`: what a server gives, and what that means
//! - `microchip`: passages from the server that Microchip runs for programs
//! - `shelf`: what was fetched before

mod address;
mod answer;
mod makers;
mod microchip;
mod robots;
mod shelf;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, atomic::AtomicBool},
    time::{Duration, Instant},
};

use ureq::{
    Agent, Error,
    http::header::LOCATION,
    tls::{RootCerts, TlsConfig},
    unversioned::transport::DefaultConnector,
};
use url::Url;

use crate::{
    Document,
    watch::{Unfinished, watched},
};
use address::PublicOnly;
use answer::{Answer, Came, MOST_HOPS};
use robots::Rules;

pub use answer::LINKS;
pub use makers::refuses;
pub use microchip::{Passage, gives_passages, passages};
pub use shelf::Kept;

/// Neither the name of this program nor anything of its user.
const CLIENT: &str = "document-reader/1.0";
/// Until a server says anything.
const FIRST: Duration = Duration::from_secs(20);
/// For one address, and for all of them when we are sent on.
const ONE: Duration = Duration::from_secs(60);
const ALL: Duration = Duration::from_secs(120);
/// For the rules of a server, which are a few lines.
const FOR_RULES: Duration = Duration::from_secs(10);
const ROBOTS: &str = "/robots.txt";
/// By RFC 9309, 2.4.
const RULES_LAST: Duration = Duration::from_secs(24 * 60 * 60);
/// What the user can do where a program can't.
const BY_HAND: &str = "Open the link in a browser, then drop the PDF in.";

/// The rules of the servers that were asked, and when.
type Known = Mutex<BTreeMap<String, (Instant, Rules)>>;
static KNOWN: Known = Mutex::new(BTreeMap::new());

/// Whether the web may be used. That is for the user to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Web {
    Off,
    Allowed,
}

/// The server that a web address names. `None` if it isn't a web address.
pub fn host(address: &str) -> Option<String> {
    address::read(address).ok()?.host_str().map(str::to_owned)
}

/// The folder that documents are kept in, those that were fetched and those that the user gave.
#[derive(Clone, Debug)]
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// The document that is kept for a web address, or for the name it was given under.
    pub fn kept(&self, of: &str) -> Option<Kept> {
        shelf::kept(&self.folder, &asked(of))
    }

    /// Whether something is kept for it, without reading it.
    pub fn has(&self, of: &str) -> bool {
        self.origin(of).is_some()
    }

    /// Where that came from in the end. The file isn't read, as many are asked for at once.
    pub fn origin(&self, of: &str) -> Option<String> {
        shelf::origin(&self.folder, &asked(of))
    }

    /// Keeps what is kept for an address for a part as well, whose own address gives nothing.
    pub fn share(&self, address: &str, of: &str) -> Result<Kept, String> {
        let kept = self.kept(address).ok_or("Nothing is kept for this address.")?;
        let bytes = fs::read(&kept.path).map_err(|e| format!("Couldn't read the document: {e}"))?;
        shelf::keep(&self.folder, &asked(of), &kept.address, &bytes)
    }

    /// Keeps a copy of a PDF from the user for a web address, or for the name of a part that has none. It takes the
    /// place of what was kept for it. The error says what the file is instead.
    pub fn keep(&self, of: &str, file: &Path, stop: &AtomicBool) -> Result<Kept, String> {
        Document::open(file, stop)?;
        let bytes = fs::read(file).map_err(|e| format!("Couldn't read the file: {e}"))?;
        let from = asked(of);
        shelf::keep(&self.folder, &from, &from, &bytes)
    }

    /// Gives the PDF at a web address: the one that is kept, or else a new one if the web may be used. The error says
    /// what came instead, and what to do about it.
    pub fn get(&self, address: &str, web: Web, stop: &AtomicBool) -> Result<Kept, String> {
        let url = address::read(address)?;
        let asked = url.to_string();
        if let Some(kept) = shelf::kept(&self.folder, &asked) {
            return Ok(kept);
        }
        if web == Web::Off {
            return Err("The web is off for this project. Allow it, or drop the PDF in.".to_owned());
        }
        let came = watched(ALL, stop, move |_| fetch(url)).map_err(|why| match why {
            Unfinished::Stopped => "Stopped.",
            Unfinished::TooLong => "The server took too long. Try again, or drop the PDF in.",
            Unfinished::Failed => "Fetching failed. Drop the PDF in.",
        })??;
        shelf::keep(&self.folder, &asked, came.from.as_str(), &came.bytes)
    }
}

/// What something is kept under. One address can be written in several ways.
fn asked(of: &str) -> String {
    address::read(of).map_or_else(|_| of.to_owned(), String::from)
}

fn fetch(url: Url) -> Result<Came, String> {
    let agent = agent();
    get(url, &KNOWN, &|url| ask(&agent, url))
}

fn agent() -> Agent {
    #[expect(
        deprecated,
        reason = "it lacks what keeps secrets from quantum computers, and datasheets are public"
    )]
    let ring = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(ring))
        .build();
    let config = Agent::config_builder()
        .user_agent(CLIENT)
        .accept("application/pdf, */*;q=0.8")
        .https_only(true)
        // One would look up names for us, and find those of its own network.
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(FIRST))
        .timeout_recv_response(Some(FIRST))
        .tls_config(tls)
        .build();
    Agent::with_parts(config, DefaultConnector::default(), PublicOnly)
}

/// Tries the new address of a document that has one first. What is said in the end is about the one that was given.
fn get(url: Url, known: &Known, ask: &dyn Fn(&Url) -> Result<Answer, String>) -> Result<Came, String> {
    if let Some(why) = makers::forbids(&url) {
        return Err(why);
    }
    let ask = |url: &Url| politely(url, known, ask);
    if let Some(new) = makers::new_address(&url)
        && let Ok(came) = answer::get(new, &ask)
    {
        return Ok(came);
    }
    answer::get(url, &ask)
}

/// Asks an address if the server lets programs do so.
fn politely(url: &Url, known: &Known, ask: &dyn Fn(&Url) -> Result<Answer, String>) -> Result<Answer, String> {
    let host = url.host_str().unwrap_or_default();
    let locked = || known.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = locked().get(host).cloned();
    let rules = match kept {
        Some((when, rules)) if when.elapsed() < RULES_LAST => rules,
        _ => {
            let rules = rules_of(url, ask)?;
            locked().insert(host.to_owned(), (Instant::now(), rules.clone()));
            rules
        }
    };
    match rules.allow(url) {
        true => ask(url),
        false => Err(format!(
            "{host} asks programs to stay away from this address. {BY_HAND}"
        )),
    }
}

/// What the server of an address asks of programs. One that gives no such file has no rules. One that doesn't answer when
/// it is asked for them, as that of ST, is taken as closed, by RFC 9309, 2.3.1.4. That is asked again the next time.
fn rules_of(url: &Url, ask: &dyn Fn(&Url) -> Result<Answer, String>) -> Result<Rules, String> {
    let mut at = address::next(url, ROBOTS).ok();
    for _ in 0..MOST_HOPS {
        let Some(asked) = &at else { break };
        let answer = ask(asked)?;
        match (answer.status, &answer.location) {
            (300..=399, Some(to)) => at = address::next(asked, to).ok(),
            (200..=299, _) => {
                let mut text = Vec::new();
                // What came before the connection broke off holds all the same.
                let _ = answer.body.take(robots::MOST_BYTES).read_to_end(&mut text);
                return Ok(Rules::read(&String::from_utf8_lossy(&text)));
            }
            (500..=599, _) => {
                let host = asked.host_str().unwrap_or("the server");
                return Err(format!("{host} doesn't say whether programs may ask. {BY_HAND}"));
            }
            _ => break,
        }
    }
    Ok(Rules::default())
}

fn ask(agent: &Agent, url: &Url) -> Result<Answer, String> {
    let host = url.host_str().unwrap_or("the server");
    let most = if url.path() == ROBOTS { FOR_RULES } else { ONE };
    let asked = agent.get(url.as_str()).config().timeout_global(Some(most)).build();
    let answer = asked.call().map_err(|e| match e {
        Error::Other(why) => why.to_string(),
        Error::HostNotFound => format!("There's no {host}. Check the address and the connection."),
        Error::Timeout(_) => format!("{host} doesn't answer. Some makers leave programs waiting. {BY_HAND}"),
        e => format!("Couldn't reach {host} over https: {e}. {BY_HAND}"),
    })?;
    let location = answer.headers().get(LOCATION);
    Ok(Answer {
        status: answer.status().as_u16(),
        // Some write other letters than ASCII into it.
        location: location.map(|to| String::from_utf8_lossy(to.as_bytes()).into_owned()),
        body: Box::new(answer.into_body().into_reader()),
    })
}
