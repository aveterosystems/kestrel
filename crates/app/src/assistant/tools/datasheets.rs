//! `read_document`: what datasheets and application notes say, by page.

use std::fmt::Write;

use ecad_assist::{StepWords, Tool};
use ecad_documents::{Document, Part, Quoted};
use serde_json::{Value, json};

use super::{Answer, Known, given, writing::counted};

/// The most letters of text in one answer.
const TEXT: usize = 20_000;
/// The most chapters that are listed. Those further down are left out first.
const CHAPTERS: usize = 60;
/// How many pages are named for some words.
const FOUND: usize = 4;

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_document",
        about: "Reads a datasheet or application note. Give everything you want of it in one call: `find` gives the page \
                that fits each of the words best and names others, `pages` gives their text, `picture` shows one, for \
                layout examples, land patterns, circuits and graphs. With neither it lists the chapters. If the user has \
                to allow or give the document, this waits for them.",
        takes: json!({
            "of": {
                "type": "string",
                "description": "A part such as “U3”, the id of a symbol, or the web address of a PDF.",
            },
            "find": {
                "type": "array", "items": { "type": "string" },
                "description": "Such as “pin functions”, “absolute maximum ratings”, “layout guidelines”.",
            },
            "pages": { "type": "array", "items": { "type": "integer" } },
            "picture": { "type": "integer", "description": "A page to look at." },
            "part": {
                "type": "array", "items": { "type": "number" },
                "description": "Only this part of the picture, larger: left, top, right, bottom, from 0 to 1.",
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
    let asked = known.document(of)?;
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
    if is_new || (words.is_empty() && pages.is_empty() && picture.is_none()) {
        reading.chapters();
    }
    for words in &words {
        reading.find(words, &mut pages)?;
    }
    reading.pages(pages);
    let pictures = match picture {
        Some(page) => vec![document.picture(page, part(&given["part"])?, &known.stop)?.png],
        None => vec![],
    };
    let figure = match (reading.read, picture) {
        (0, Some(page)) => format!("page {page}"),
        (0, None) => counted(document.page_count(), "page"),
        (read, _) => counted(read, "page"),
    };
    let count = counted(document.page_count(), "page");
    let head = format!("{name}, {count}. Where you give a figure of it, name the page like this: {name}, page 3.");
    Ok(Answer {
        text: format!("{head}\n{}", reading.in_words()),
        figure,
        pictures,
    })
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
        for chapter in up_to(deepest).take(CHAPTERS) {
            let _ = writeln!(self.quoted, "page {}: {}", chapter.page, chapter.title);
        }
    }

    /// The page that fits the words best is read, and the others are named with what they say.
    fn find(&mut self, words: &str, pages: &mut Vec<usize>) -> Result<(), String> {
        let found = self.document.find(words, FOUND, &self.known.stop)?;
        let Some(best) = found.first() else {
            self.notes.push(format!("Nothing on “{words}”."));
            return Ok(());
        };
        self.notes.push(format!("“{words}”: best on page {}.", best.page));
        pages.push(best.page);
        if let [_, others @ ..] = &found[..]
            && !others.is_empty()
        {
            let _ = writeln!(self.quoted, "\nAlso on {words}:");
            for other in others {
                let _ = writeln!(
                    self.quoted,
                    "page {}: {}",
                    other.page,
                    other.lines.plain().replace('\n', " / ")
                );
            }
        }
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
