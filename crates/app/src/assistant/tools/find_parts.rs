//! `find_parts`: what there is in the libraries to build with.

use ecad_assist::{StepWords, Tool};
use ecad_documents::refuses;
use ecad_parts::{Index, SymbolPlace};
use serde_json::{Value, json};

use super::{Answer, Known, alike::shortened, steps::named, writing::counted};

/// How many are listed.
const MOST: usize = 25;
/// The same where no part has all of the words, as those further down have less and less to do with them.
const MOST_NEAR: usize = 10;

pub(super) fn tool() -> Tool {
    Tool {
        name: "find_parts",
        about: "Searches the symbol libraries of the project and of KiCad for parts to build with. Gives the id, \
                description, number of pins and usual footprint. Use the words of a library: “LDO 3.3V”, \
                “USB_C_Receptacle”, “Device:R”.",
        takes: json!({
            "words": { "type": "string", "description": "Two or three work best." },
        }),
        needs: &["words"],
        changes: false,
        words: StepWords {
            running: "Looking in the libraries for",
            done: "Looked in the libraries for",
            failed: "Couldn't look in the libraries for",
            what: |given| named(given, "words", "parts"),
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    // An id as it is written, such as `Device:R`, is a library and a name to look for.
    let words = given["words"].as_str().unwrap_or_default().replace(':', " ");
    if words.trim().is_empty() {
        return Err("Say what to look for, such as “LDO 3.3V”.".to_owned());
    }
    let search = known.libraries.search();
    if search.index.symbols.is_empty() {
        return Err("There are no symbol libraries. KiCad isn't installed, or its libraries aren't.".to_owned());
    }
    let all = search.find(&words, None, None).places;
    let list = |places: &[SymbolPlace], most: usize| {
        let lines = places.iter().filter_map(|place| about(known, &search.index, *place));
        shortened(lines.take(most))
    };
    if !all.is_empty() {
        let head = match all.len() {
            count if count > MOST => format!("{count} parts, the best {MOST} of them. Use more words for fewer."),
            count => format!("{}:", counted(count, "part")),
        };
        return Ok(Answer {
            text: format!("{head}\n{}", list(&all, MOST)),
            figure: counted(all.len(), "part"),
            ..Answer::default()
        });
    }
    let (near, has): (Vec<_>, Vec<_>) = search.nearest(&words).into_iter().unzip();
    let text = match has.first() {
        None => "No part has any of these words. Try the kind of part or a maker's number.".to_owned(),
        Some(has) => format!(
            "No part has all of these words. {} with {has} of them, the best first:\n{}",
            counted(near.len(), "part"),
            list(&near, MOST_NEAR)
        ),
    };
    Ok(Answer {
        text,
        figure: "none".to_owned(),
        ..Answer::default()
    })
}

fn about(known: &Known, index: &Index, place: SymbolPlace) -> Option<String> {
    let (library, symbol) = index.symbol(place)?;
    let pins = symbol.pins.split_whitespace().count();
    let mut line = format!(
        "- {}: {}, {}",
        library.id(symbol),
        symbol.description,
        counted(pins, "pin")
    );
    if !symbol.footprint.is_empty() {
        line += &format!(", footprint {}", symbol.footprint);
    }
    // For choosing between two that do the same job.
    if known.documents.has(&symbol.datasheet) {
        line += ", datasheet is here";
    } else if refuses(&symbol.datasheet) {
        line += ", its maker refuses the datasheet to programs";
    }
    Some(line)
}
