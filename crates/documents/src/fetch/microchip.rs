//! What Microchip's documents say of a part, by the server it runs for programs that answer questions. Its
//! `robots.txt` keeps programs away from the PDFs. The terms of this server let programs such as this one ask it for
//! what is public: see `docs/DATASHEETS.md`.

use std::{sync::atomic::AtomicBool, time::Duration};

use serde_json::{Value, json};
use ureq::Agent;

use super::{Web, agent, host};
use crate::watch::{Unfinished, watched};

const SERVER: &str = "https://api.microchip.com/mcp/resources";
/// For all questions together.
const PATIENCE: Duration = Duration::from_secs(60);
/// Documents of other parts are among the answers, so more are asked for than are wanted.
const ASKED: usize = 15;
/// How many passages are kept for one question.
const KEPT: usize = 5;
/// The most letters of a question, which are enough for what a chapter is called.
const QUESTION: usize = 120;
const MOST_BYTES: u64 = 4 << 20;

/// A piece of a document that a maker's own server gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// What the document is called.
    pub title: String,
    /// Where the document is, if the server says so.
    pub address: Option<String>,
    pub page: Option<usize>,
    /// Somebody else's words, to be handed on as a [`crate::Quoted`].
    pub text: String,
}

/// Whether the maker whose document this address names has a server that is asked for passages.
pub fn gives_passages(address: &str) -> bool {
    host(address).is_some_and(|host| {
        ["microchip.com", "atmel.com"]
            .iter()
            .any(|own| host == *own || host.ends_with(&format!(".{own}")))
    })
}

/// What the documents of a part say on each of some subjects, each passage once. The name of the part and the subjects
/// go out.
pub fn passages(part: &str, subjects: &[String], web: Web, stop: &AtomicBool) -> Result<Vec<Passage>, String> {
    if web == Web::Off {
        return Err("The web is off for this project.".to_owned());
    }
    let part = base(part).to_owned();
    let questions: Vec<String> = subjects.iter().map(|subject| question(&part, subject)).collect();
    watched(PATIENCE, stop, move |_| {
        let agent = agent();
        let mut all: Vec<Passage> = vec![];
        for question in questions {
            let found = read(&ask(&agent, &question)?)?;
            for passage in about(&part, &found).into_iter().take(KEPT) {
                if !all.contains(&passage) {
                    all.push(passage);
                }
            }
        }
        Ok(all)
    })
    .map_err(|why| match why {
        Unfinished::Stopped => "Stopped.",
        Unfinished::TooLong => "Microchip's server took too long.",
        Unfinished::Failed => "Asking Microchip's server failed.",
    })?
}

/// The name of a part without its package and options: ATtiny1614 of ATtiny1614-SS.
fn base(part: &str) -> &str {
    part.split(|c: char| !c.is_alphanumeric()).next().unwrap_or(part)
}

fn question(part: &str, subject: &str) -> String {
    format!("{part} {subject}").chars().take(QUESTION).collect()
}

/// Asks by the Model Context Protocol, revision 2025-06-18, over HTTP. One call needs no session.
fn ask(agent: &Agent, question: &str) -> Result<String, String> {
    let call = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "search_microchip_product_documents",
            "arguments": { "query": question, "limit": ASKED },
        },
    });
    let asked = agent.post(SERVER).header("Content-Type", "application/json");
    let asked = asked.header("Accept", "application/json, text/event-stream");
    let answer = asked.send(call.to_string());
    let mut answer = answer.map_err(|e| format!("Couldn't ask Microchip's server: {e}."))?;
    if !answer.status().is_success() {
        return Err(format!(
            "Microchip's server gave no answer ({}).",
            answer.status().as_u16()
        ));
    }
    let body = answer.body_mut().with_config().limit(MOST_BYTES);
    body.read_to_string()
        .map_err(|e| format!("Microchip's server broke off: {e}."))
}

/// The documents of an answer. It comes as an event or as it is, and holds another JSON text.
fn read(answer: &str) -> Result<Vec<Value>, String> {
    let lines = answer.lines().filter_map(|line| line.strip_prefix("data:"));
    let read = lines
        .chain([answer])
        .find_map(|text| serde_json::from_str::<Value>(text.trim()).ok());
    let inside = read.as_ref().and_then(|answer| {
        let text = answer["result"]["content"][0]["text"].as_str()?;
        serde_json::from_str::<Value>(text).ok()
    });
    let documents = inside
        .as_ref()
        .and_then(|inside| inside["data"]["documents"].as_array());
    documents
        .cloned()
        .ok_or_else(|| "Microchip's server gave an answer that can't be read.".to_owned())
}

/// The passages that name the part, as the server gives those of similar parts as well.
fn about(part: &str, documents: &[Value]) -> Vec<Passage> {
    let part = part.to_lowercase();
    let names = |text: &str| part.len() >= 4 && text.to_lowercase().contains(&part);
    let one = |document: &Value| {
        let (title, text) = (document["title"].as_str()?, document["content"].as_str()?);
        let mut keywords = document["keywords"].as_array().into_iter().flatten();
        let is_it = names(title) || names(text) || keywords.any(|word| word.as_str().is_some_and(names));
        let link = document["url"].as_str().filter(|link| host(link).is_some());
        let of_link = link.and_then(|link| link.split_once("#page="));
        let page = of_link.map(|(_, page)| page).or_else(|| printed_page(text));
        is_it.then(|| Passage {
            title: title.trim().to_owned(),
            address: link.map(|link| link.split(['?', '#']).next().unwrap_or(link).to_owned()),
            page: page.and_then(|page| page.parse().ok()),
            text: text.replace('\r', "").trim().to_owned(),
        })
    };
    documents.iter().filter_map(one).collect()
}

/// The number at the foot of a page, as in "DS40002021C-page 17". Only one that ends a passage is that of its page, as
/// a passage can begin with the foot of another.
fn printed_page(text: &str) -> Option<&str> {
    let (_, page) = text.trim_end().rsplit_once("-page ")?;
    page.bytes().all(|c| c.is_ascii_digit()).then_some(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_gives_the_passages_of_the_part_alone() {
        let documents = json!({ "data": { "documents": [
            { "title": "ATtiny1614/1616 Data Sheet", "content": "DS40002021C-page 17\r\n4.1 14-Pin SOIC\r\nDS40002021C-page 16", "keywords": [] },
            { "title": "ATtiny1614", "content": "Figure 38-58", "keywords": [],
              "url": "https://ww1.microchip.com/a/40001893B.pdf?utm_source=mchpmcp#page=476" },
            { "title": "Another family", "content": "See the table", "keywords": ["ATTINY1614"] },
            { "title": "ATmega328P", "content": "Pinout", "keywords": ["ATmega328P"] },
        ] } });
        let answer = json!({ "result": { "content": [{ "type": "text", "text": documents.to_string() }] } });
        for answer in [format!("event: message\ndata: {answer}\n\n"), answer.to_string()] {
            let found = about(base("ATtiny1614-SS"), &read(&answer).unwrap());
            assert_eq!(found.len(), 3, "{found:?}");
            assert_eq!((found[0].page, &found[0].address), (Some(16), &None));
            assert_eq!(
                found[0].text,
                "DS40002021C-page 17\n4.1 14-Pin SOIC\nDS40002021C-page 16"
            );
            assert_eq!(found[1].page, Some(476));
            let address = found[1].address.as_deref();
            assert_eq!(address, Some("https://ww1.microchip.com/a/40001893B.pdf"));
            assert_eq!(found[2].page, None);
        }
        assert!(read("<html>").is_err() && read(r#"{"error":{"code":1}}"#).is_err());
    }

    #[test]
    fn it_is_asked_about_its_own_parts_and_only_with_leave() {
        assert!(gives_passages("http://ww1.microchip.com/a.pdf") && gives_passages("https://www.atmel.com/a.pdf"));
        assert!(!gives_passages("https://microchip.com.example.org/a.pdf") && !gives_passages("MCP73831"));
        assert_eq!(question("MCP73831", &"x".repeat(500)).len(), QUESTION);
        let go_on = AtomicBool::new(false);
        assert!(passages("MCP73831", &["pinout".to_owned()], Web::Off, &go_on).is_err());
    }

    #[test]
    #[ignore = "asks Microchip's server"]
    fn the_server_knows_the_pins_of_a_part() {
        let subjects = ["pinout".to_owned(), "absolute maximum ratings".to_owned()];
        let found = passages("ATtiny1614-SS", &subjects, Web::Allowed, &AtomicBool::new(false)).unwrap();
        println!("{found:#?}");
        assert!(found.iter().any(|passage| passage.text.contains("VDD")));
    }
}
