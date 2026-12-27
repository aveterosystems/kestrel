//! What a server gives for an address, and what that means for whoever wanted a PDF.

use std::io::Read;

use url::Url;

use super::{BY_HAND, address};
use crate::document::{MOST_BYTES, not_a_pdf};

/// The most times a server may send us on.
pub(super) const MOST_HOPS: usize = 8;
/// The most links that are named from a page that came instead of a document.
const MOST_LINKS: usize = 8;
/// Stands before the PDFs that a page links to which came instead of one, in what is said of it.
pub const LINKS: &str = "PDFs it links to:";

/// What a server answered.
pub(super) struct Answer {
    pub status: u16,
    /// Where it sends us on to.
    pub location: Option<String>,
    pub body: Box<dyn Read>,
}

/// A document as it came.
#[derive(Debug)]
pub(super) struct Came {
    pub bytes: Vec<u8>,
    /// The last of the addresses we were sent on to.
    pub from: Url,
}

/// Gets the PDF at an address, going where we are sent. `ask` asks one address.
pub(super) fn get(start: Url, ask: &dyn Fn(&Url) -> Result<Answer, String>) -> Result<Came, String> {
    let mut from = start;
    for _ in 0..=MOST_HOPS {
        let answer = ask(&from)?;
        match (answer.status, &answer.location) {
            (300..=399, Some(to)) => from = address::next(&from, to)?,
            (200..=299, _) => {
                let bytes = whole(answer.body)?;
                let Some(what) = not_a_pdf(&bytes) else {
                    return Ok(Came { bytes, from });
                };
                match shown_in(&bytes, &from) {
                    Some(inside) => from = inside,
                    None => return Err(instead(what, &bytes, &from)),
                }
            }
            (status, _) => return Err(refused(status, from.host_str().unwrap_or("The server"))),
        }
    }
    Err(format!(
        "The link sends on more than {MOST_HOPS} times. Download the PDF and drop it in."
    ))
}

fn whole(body: Box<dyn Read>) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = body.take(MOST_BYTES + 1).read_to_end(&mut bytes);
    read.map_err(|e| format!("The connection broke off: {e}. Try again."))?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!(
            "The document is larger than {} MB and wasn't fetched.",
            MOST_BYTES >> 20
        ));
    }
    Ok(bytes)
}

fn instead(what: &str, bytes: &[u8], from: &Url) -> String {
    if !what.contains("web page") {
        return format!("The link doesn't give a PDF. {what}");
    }
    let links = pdf_links(&String::from_utf8_lossy(bytes), from);
    let links = if links.is_empty() {
        String::new()
    } else {
        format!(" {LINKS} {}", links.join(" "))
    };
    format!("The link gives a web page and not a PDF. Drop the PDF in.{links}")
}

/// The PDF that a page only stands around: one that was asked for as a PDF and names a single other one, on a server of
/// the same owner. LCSC shows its documents so.
fn shown_in(page: &[u8], from: &Url) -> Option<Url> {
    if !is_pdf(from) {
        return None;
    }
    let page = String::from_utf8_lossy(page);
    let words = page.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'));
    let named = words.filter(|word| word.starts_with("https://"));
    let named = named.filter_map(|word| address::next(from, word).ok());
    let mut others: Vec<Url> = named
        .filter(|url| is_pdf(url) && url.path() != from.path() && owner(url) == owner(from))
        .collect();
    others.sort();
    others.dedup();
    match &others[..] {
        [one] => Some(one.clone()),
        _ => None,
    }
}

fn is_pdf(url: &Url) -> bool {
    url.path().to_lowercase().ends_with(".pdf")
}

/// The end of the name of a server, which those of one owner share.
fn owner(url: &Url) -> Option<&str> {
    let host = url.host_str()?;
    let start = host.rmatch_indices('.').nth(1).map_or(0, |(place, _)| place + 1);
    Some(&host[start..])
}

/// The PDFs that a web page links to. Those that are called what its title says come first, as a page of a part links to
/// many others.
fn pdf_links(page: &str, from: &Url) -> Vec<String> {
    let values = page.split("href=").skip(1).filter_map(|rest| {
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        rest[1..].split(quote).next()
    });
    let mut links: Vec<String> = Vec::new();
    for url in values.filter_map(|link| address::next(from, &link.replace("&amp;", "&")).ok()) {
        let link = String::from(url.clone());
        if is_pdf(&url) && link.len() < 300 && !links.contains(&link) {
            links.push(link);
        }
    }
    let title = page.split_once("<title").and_then(|(_, rest)| rest.split_once('>'));
    let title = title.map_or("", |(_, rest)| rest.split('<').next().unwrap_or_default());
    let title = title.to_lowercase();
    let names_part = |word: &str| word.len() >= 4 && word.contains(|c: char| c.is_ascii_digit());
    let parts: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| names_part(word))
        .collect();
    let file = |link: &str| link.rsplit('/').next().unwrap_or_default().to_lowercase();
    links.sort_by_key(|link| !parts.iter().any(|part| file(link).contains(part)));
    links.truncate(MOST_LINKS);
    links
}

fn refused(status: u16, host: &str) -> String {
    let what = match status {
        401 | 402 | 403 | 406 | 429 => format!("{host} refuses to give this to a program ({status})."),
        404 | 410 => format!("{host} says there's nothing at this address ({status}). Some makers say so to programs."),
        500.. => format!("{host} has a fault ({status}). Try again later."),
        _ => format!("{host} gave no document ({status})."),
    };
    format!("{what} {BY_HAND}")
}
