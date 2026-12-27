//! `find`: parts and nets by any of their words.

use ecad_assist::{StepWords, Tool};
use ecad_nets::property;
use serde_json::{Value, json};

use super::{
    Answer, Known,
    steps::named,
    writing::{counted, listed},
};
use crate::design::names::{by_name, footprint_name, is_found};

/// How many of each kind are listed.
const MOST: usize = 60;

pub(super) fn tool() -> Tool {
    Tool {
        name: "find",
        about: "Finds parts by reference, value, footprint, description or any field, and nets by name. Gives them in \
                short. An empty list of words gives everything there is.",
        takes: json!({
            "words": {
                "type": "string",
                "description": "Part of a name or value, such as “100n”, “USB” or “STM32”. All words have to be there.",
            },
        }),
        needs: &["words"],
        changes: false,
        words: StepWords {
            running: "Looking for",
            done: "Looked for",
            failed: "Couldn't look for",
            what: |given| named(given, "words", "parts and nets"),
        },
    }
}

/// The parts that are in the schematic and not on the board yet.
fn only_drawn(known: &Known, words: &[&str]) -> Vec<String> {
    let facts = &known.design.facts;
    let new = facts
        .symbols
        .keys()
        .filter(|name| !facts.part_of.contains_key(&***name));
    let mut found: Vec<String> = new
        .filter_map(|name| {
            let symbol = known.symbol(name)?;
            let text = |field| property(&symbol.properties, field).unwrap_or("");
            let fields = symbol.properties.iter().map(|field| &*field.text.text);
            let all = fields.chain([&**name]).collect::<Vec<_>>().join(" ").to_lowercase();
            let is_it = words.iter().all(|word| all.contains(word));
            is_it.then(|| {
                format!(
                    "- {name}: {}, {}, not on the board yet",
                    text("Value"),
                    footprint_name(text("Footprint"))
                )
            })
        })
        .collect();
    found.sort_by(|a, b| by_name(a, b));
    found
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let words = given["words"].as_str().unwrap_or_default().to_lowercase();
    let words: Vec<&str> = words.split_whitespace().collect();
    let design = &known.design;
    let parts: Vec<String> = design
        .facts
        .part_list
        .iter()
        .filter_map(|&part| {
            let part = design.board.footprints.get(part)?;
            let mut all = format!(
                "{} {} {}",
                part.reference(),
                part.library,
                part.description.as_deref().unwrap_or("")
            );
            for field in &part.properties {
                all = all + " " + &field.value;
            }
            let all = all.to_lowercase();
            let is_it = words.iter().all(|word| all.contains(word));
            is_it.then(|| {
                format!(
                    "- {}: {}, {}",
                    part.reference(),
                    part.value(),
                    footprint_name(&part.library)
                )
            })
        })
        .collect();
    let mut parts = parts;
    parts.extend(only_drawn(known, &words));
    let nets: Vec<String> = design
        .facts
        .net_list
        .iter()
        .filter_map(|&net| {
            let name = design.net_marked(net);
            let whole = known.whole_name(net).to_lowercase();
            let is_it = words.iter().all(|word| is_found(&name, word) || whole.contains(word));
            is_it.then(|| known.net_name(net))
        })
        .collect();
    let figure = counted(parts.len() + nets.len(), "match").replace("matchs", "matches");
    let mut out = vec![format!("{}:", counted(parts.len(), "part"))];
    out.extend(parts.iter().take(MOST).cloned());
    if parts.len() > MOST {
        out.push(format!("and {} more, use more words", parts.len() - MOST));
    }
    out.push(format!("{}: {}", counted(nets.len(), "net"), listed(nets, MOST * 2)));
    Ok(Answer {
        text: out.join("\n"),
        figure,
        ..Answer::default()
    })
}
