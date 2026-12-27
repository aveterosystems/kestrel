//! Getting a document from the web, if the caller allows it, and keeping it.
//!
//! We say plainly that we are a program. A maker that gives its documents to browsers only is not tricked: the user
//! gets the file and drops it in.
//!
//! - `address`: which addresses are asked
//! - `answer`: what a server gives, and what that means
//! - `shelf`: what was fetched before

mod address;
mod answer;
mod shelf;
#[cfg(test)]
mod tests;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    sync::atomic::AtomicBool,
    time::Duration,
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
use answer::{Answer, Came};

pub use answer::LINKS;
pub use shelf::Kept;

/// Neither the name of this program nor anything of its user.
const CLIENT: &str = "document-reader/1.0";
/// Until a server says anything.
const FIRST: Duration = Duration::from_secs(20);
/// For one address, and for all of them when we are sent on.
const ONE: Duration = Duration::from_secs(60);
const ALL: Duration = Duration::from_secs(120);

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
        .timeout_global(Some(ONE))
        .tls_config(tls)
        .build();
    let agent = Agent::with_parts(config, DefaultConnector::default(), PublicOnly);
    answer::get(url, &|url| ask(&agent, url))
}

fn ask(agent: &Agent, url: &Url) -> Result<Answer, String> {
    let host = url.host_str().unwrap_or("the server");
    let by_hand = "Open the link in a browser, then drop the PDF in.";
    let answer = agent.get(url.as_str()).call().map_err(|e| match e {
        Error::Other(why) => why.to_string(),
        Error::HostNotFound => format!("There's no {host}. Check the address and the connection."),
        Error::Timeout(_) => format!("{host} doesn't answer. Some makers leave programs waiting. {by_hand}"),
        e => format!("Couldn't reach {host} over https: {e}. {by_hand}"),
    })?;
    let location = answer.headers().get(LOCATION);
    Ok(Answer {
        status: answer.status().as_u16(),
        // Some write other letters than ASCII into it.
        location: location.map(|to| String::from_utf8_lossy(to.as_bytes()).into_owned()),
        body: Box::new(answer.into_body().into_reader()),
    })
}
