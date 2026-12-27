//! What the maker's own server says of a part, for `read_document`, where the maker keeps programs from the document
//! itself. Microchip does.

use std::fmt::Write;

use ecad_documents::{Passage, Quoted, Web, gives_passages, passages};
use serde_json::Value;

use super::{Answer, Known, given, writing::counted};
use crate::assistant::documents::Asked;

const HEAD: &str = "The maker keeps programs from the PDF, so these are passages that its own server gave. Mind which \
                    document each is from, as some are of boards or of other versions. For whole pages or pictures ask \
                    for pages, and the user is asked for the PDF. Name the page of a figure like this, each time in full:";

/// Passages in place of a document that isn't here. `None` if there is nothing of the kind, or if more than words is
/// wanted.
pub(super) fn answer(known: &Known, asked: &Asked, given: &Value) -> Result<Option<Answer>, String> {
    let documents = &known.documents;
    let is_wanted = given["picture"].is_null() && given["pages"].is_null() && !asked.is_elsewhere();
    let is_theirs = asked.address.as_deref().is_some_and(gives_passages);
    let (Some(part), true) = (asked.part(), is_wanted && is_theirs && asked.is_usual) else {
        return Ok(None);
    };
    if documents.has(&asked.of) || !documents.is_web_allowed() {
        return Ok(None);
    }
    let subjects = given::names(given, "find");
    if subjects.is_empty() {
        return Err(
            "The maker keeps programs from this PDF, but its server gives passages. Say in find what you need."
                .to_owned(),
        );
    }
    // Its server may be out of reach, and then the user can still give the document.
    let found = passages(part, &subjects, Web::Allowed, &known.stop).unwrap_or_default();
    let Some(first) = found.first() else { return Ok(None) };
    documents.note_passages(asked);
    let example = format!("{}, page {}.", first.title, first.page.unwrap_or(3));
    let quoted = Quoted::new(in_words(&found));
    for passage in &found {
        documents.note(&source_of(passage));
    }
    Ok(Some(Answer {
        text: format!("{HEAD} {example}\n{quoted}"),
        figure: counted(found.len(), "passage"),
        ..Answer::default()
    }))
}

fn source_of(passage: &Passage) -> Asked {
    Asked {
        name: passage.title.clone(),
        of: passage.address.clone().unwrap_or_else(|| passage.title.clone()),
        address: passage.address.clone(),
        is_usual: false,
    }
}

fn in_words(found: &[Passage]) -> String {
    let mut out = String::new();
    for passage in found {
        let page = passage.page.map_or(String::new(), |page| format!(", page {page}"));
        let _ = writeln!(out, "{}{page}:\n{}\n", passage.title, passage.text);
    }
    out.trim_end().to_owned()
}
