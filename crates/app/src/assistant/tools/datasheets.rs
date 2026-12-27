//! `read_document`: what datasheets and application notes say, by page.

use std::fmt::Write;

use ecad_assist::{StepWords, Tool};
use ecad_documents::{Chapter, Document, Part, Quoted};
use serde_json::{Value, json};

use super::{Answer, Known, given, passages, writing::counted};
use crate::assistant::documents::Asked;

pub(super) const NAME: &str = "read_document";
/// The most letters of text in one answer. It is more than other tools give, as each further call sends all that was
/// said before once more. Claude Code takes 25,000 tokens.
const TEXT: usize = 40_000;
/// The most chapters that are listed. Those further down are left out first.
const CHAPTERS: usize = 60;
/// How many parts are named whose datasheet wasn't read.
const NAMED: usize = 12;
/// How many pages are named for some words.
const FOUND: usize = 4;

pub(super) fn tool() -> Tool {
    Tool {
        name: NAME,
        about: "Reads a datasheet or application note. Ask for everything in one call: `find` gives the page that fits \
                each of the words best, `pages` gives their text, `picture` shows one, for layout examples, land \
                patterns, circuits and graphs. With neither it lists the chapters.",
        takes: json!({
            "of": {
                "type": "string",
                "description": "A part such as “U3”, the id of a symbol, or the web address of a PDF.",
            },
            "address": {
                "type": "string",
                "description": "Another web address to get it from, once its own fails.",
            },
            "find": {
                "type": "array", "items": { "type": "string" },
                "description": "Such as “pin functions”, “layout guidelines”.",
            },
            "pages": { "type": "array", "items": { "type": "integer" } },
            "picture": { "type": "integer", "description": "A page to look at." },
            "part": {
                "type": "array", "items": { "type": "number" },
                "description": "Only this part of it, larger: left, top, right, bottom, 0 to 1.",
            },
        }),
        needs: &["of"],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |given| {
                let of = given["of"].as_str().unwrap_or("a document").trim_end_matches('/');
                match of.contains("://") {
                    true => of.rsplit('/').next().unwrap_or(of).to_owned(),
                    false => format!("the datasheet of {of}"),
                }
            },
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let of = given["of"].as_str().filter(|of| !of.trim().is_empty());
    let of = of.ok_or("Say which document: a part such as U3, the id of a symbol, or a web address.")?;
    let asked = known.document(of, given["address"].as_str())?;
    if let Some(answer) = passages::answer(known, &asked, given)? {
        return Ok(answer);
    }
    let document = known.documents.get(&asked, &known.stop)?;
    let (name, is_new) = known.documents.note(&asked);
    let mut reading = Reading {
        document: &document,
        known,
        notes: vec![],
        quoted: String::new(),
        left_out: vec![],
        read: 0,
    };
    let (words, picture) = (given::names(given, "find"), page(&given["picture"]));
    let mut pages: Vec<usize> = given["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(page)
        .collect();
    let is_other = is_new
        && asked
            .part()
            .is_some_and(|part| document.names(part, &known.stop) == Some(false));
    if is_other {
        let part = asked.part().unwrap_or_default();
        let words =
            "Its first pages don't name {part}. Make sure that it is the right document before you use a figure.";
        reading.notes.push(words.replace("{part}", part));
    }
    if is_new || (words.is_empty() && pages.is_empty() && picture.is_none()) {
        reading.chapters();
    }
    for words in &words {
        reading.find(words, &mut pages)?;
    }
    reading.pages(pages);
    let pictures = match picture {
        Some(page) => {
            let part = part(&given["part"])?;
            let picture = document.picture(page, part, &known.stop)?;
            if let Some(part) = part {
                known.documents.note_look(&asked.of, page, part);
            }
            vec![picture.png]
        }
        None => vec![],
    };
    let figure = match (reading.read, picture) {
        (0, Some(page)) => format!("page {page}"),
        (0, None) => counted(document.page_count(), "page"),
        (read, _) => counted(read, "page"),
    };
    let count = counted(document.page_count(), "page");
    let head = format!("{name}, {count}. Name the page of a figure like this, each time in full: {name}, page 3.");
    Ok(Answer {
        text: format!("{head}\n{}", reading.in_words()),
        figure,
        pictures,
    })
}

/// Names the parts of the draft whose datasheet wasn't read. It comes with each block of a circuit, as values are chosen
/// right after.
pub(super) fn unread(known: &Known) -> String {
    let all = known.unread();
    if all.is_empty() {
        return String::new();
    }
    let part = |(reference, asked): &(String, Asked)| match asked.part() {
        Some(part) => format!("{reference} ({part})"),
        None => reference.clone(),
    };
    let named: Vec<String> = all.iter().take(NAMED).map(part).collect();
    let more = match all.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!(
        "\nDatasheets not read yet: {}{more}. Read them before you count on any value around these parts, or tell the \
         user which one is missing.",
        named.join(", ")
    )
}

/// What an answer is made of.
struct Reading<'a> {
    document: &'a Document,
    known: &'a Known,
    /// Words of ours.
    notes: Vec<String>,
    /// Words of the document, with the pages they are from.
    quoted: String,
    left_out: Vec<usize>,
    /// How many pages were read in full.
    read: usize,
}

impl Reading<'_> {
    fn chapters(&mut self) {
        let all = self.document.chapters();
        let up_to = |depth| all.iter().filter(move |chapter| chapter.depth <= depth);
        let deepest = (0..8)
            .rev()
            .find(|depth| up_to(*depth).count() <= CHAPTERS)
            .unwrap_or(0);
        if all.is_empty() {
            self.notes.push("It lists no chapters. Use find.".to_owned());
            return;
        }
        self.quoted += "Chapters:\n";
        let listed: Vec<&Chapter> = up_to(deepest).take(CHAPTERS).collect();
        for on_page in listed.chunk_by(|a, b| a.page == b.page) {
            let titles: Vec<&str> = on_page.iter().map(|chapter| chapter.title.as_str()).collect();
            let _ = writeln!(self.quoted, "page {}: {}", on_page[0].page, titles.join("; "));
        }
    }

    /// The page that fits the words best is read, and the others are named.
    fn find(&mut self, words: &str, pages: &mut Vec<usize>) -> Result<(), String> {
        let found = self.document.find(words, FOUND, &self.known.stop)?;
        let found: Vec<String> = found.iter().map(|found| found.page.to_string()).collect();
        self.notes.push(match &found[..] {
            [] => format!("Nothing on “{words}”."),
            [best] => format!("“{words}”: page {best}."),
            [best, others @ ..] => format!("“{words}”: page {best}. Perhaps also {}.", others.join(", ")),
        });
        pages.extend(found.first().and_then(|best| best.parse::<usize>().ok()));
        Ok(())
    }

    /// The text of pages, each once and as many as there is room for.
    fn pages(&mut self, mut pages: Vec<usize>) {
        let mut seen = std::collections::HashSet::new();
        pages.retain(|page| seen.insert(*page));
        for page in pages {
            let text = match self.document.text(page, &self.known.stop) {
                Ok(text) => text,
                Err(why) => {
                    self.notes.push(why);
                    continue;
                }
            };
            let room = TEXT.saturating_sub(self.quoted.len());
            // One that is longer than all the room is cut rather than never read.
            if text.plain().len() > room && self.read > 0 {
                self.left_out.push(page);
                continue;
            }
            let _ = writeln!(self.quoted, "\nPage {page}:\n{}", cut(text.plain(), room));
            self.read += 1;
        }
    }

    fn in_words(mut self) -> String {
        if !self.left_out.is_empty() {
            let pages: Vec<String> = self.left_out.iter().map(usize::to_string).collect();
            self.notes
                .push(format!("No room for page {}. Ask for it by itself.", pages.join(", ")));
        }
        if !self.quoted.is_empty() {
            self.notes.push(Quoted::new(self.quoted.trim()).to_string());
        }
        self.notes.join("\n")
    }
}

/// As many whole lines as there is room for.
fn cut(text: &str, room: usize) -> &str {
    if text.len() <= room {
        return text;
    }
    let end = (0..=room).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    &text[..text[..end].rfind('\n').unwrap_or(end)]
}

fn page(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

fn part(value: &Value) -> Result<Option<Part>, String> {
    let sides: Vec<f32> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|side| Some(side.as_f64()? as f32))
        .collect();
    match sides[..] {
        _ if value.is_null() => Ok(None),
        [left, top, right, bottom] => Ok(Some(Part {
            left,
            top,
            right,
            bottom,
        })),
        _ => Err("part takes four figures from 0 to 1: left, top, right, bottom.".to_owned()),
    }
}
