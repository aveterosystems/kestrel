//! `read_parts`: all that is known of some parts, with their pins.

use ecad_assist::{StepWords, Tool};
use ecad_model::{Footprint, PadKind, Side};
use serde_json::{Value, json};

use super::{
    Answer, Known, given,
    steps::named,
    writing::{at, listed},
};
use crate::design::names::{by_name, footprint_name};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_parts",
        about: "Everything known of the parts named: value, footprint, fields, sheet, place on the board, and each pin \
                with its name, type and net.",
        takes: json!({
            "parts": { "type": "array", "items": { "type": "string" }, "description": "References, such as U3." },
            "pins": {
                "type": "array", "items": { "type": "string" },
                "description": "Only the pins with these numbers or names. Leave it out for all of them.",
            },
        }),
        needs: &["parts"],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |given| named(given, "parts", "parts"),
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let names = given::names(given, "parts");
    if names.is_empty() {
        return Err("Give the references of the parts, such as U3.".to_owned());
    }
    let pins = given::names(given, "pins");
    let one = |name: &String| {
        let part = known.part(name)?;
        let part = &known.design.board.footprints[part];
        Ok(format!("{}\n{}", about(known, part), its_pins(known, part, &pins)))
    };
    let all: Result<Vec<String>, String> = names.iter().map(one).collect();
    Ok(Answer::new(all?.join("\n\n")))
}

fn about(known: &Known, part: &Footprint) -> String {
    let design = &known.design;
    let name = part.reference();
    let mut out = vec![format!(
        "{name}: {}, footprint {}",
        part.value(),
        footprint_name(&part.library)
    )];
    if let Some(words) = &part.description {
        out.push(format!("Description: {words}"));
    }
    let said = ["Reference", "Value", "Footprint", "Description"];
    let fields = part
        .properties
        .iter()
        .filter(|f| !said.contains(&&*f.name) && !f.value.is_empty() && *f.value != *"~");
    let fields: Vec<String> = fields.map(|f| format!("{}: {}", f.name, f.value)).collect();
    if !fields.is_empty() {
        out.push(format!("Fields: {}", listed(fields, 40)));
    }
    if let Some(uses) = design.facts.symbols.get(name) {
        let sheets = uses.iter().map(|(sheet, _)| design.sheet_name(*sheet));
        out.push(format!("Sheet: {}", listed(sheets, 10)));
    }
    if design.has_board {
        let side = if part.side == Side::Bottom { "bottom" } else { "top" };
        out.push(format!(
            "On the {side} at {}, turned {}°",
            at(part.place.at),
            part.place.angle
        ));
    }
    let flags = [
        (part.flags.do_not_fit, "not fitted"),
        (part.flags.not_in_bom, "not in the bill of materials"),
        (part.locked, "locked"),
    ];
    let flags: Vec<&str> = flags
        .into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, words)| words)
        .collect();
    if !flags.is_empty() {
        out.push(format!("It is {}", flags.join(", ")));
    }
    out.join("\n")
}

/// One line for each pin, although it may have several pads.
fn its_pins(known: &Known, part: &Footprint, wanted: &[String]) -> String {
    let pads = part
        .pads
        .iter()
        .filter(|pad| !pad.number.is_empty() && pad.kind != PadKind::Unplated);
    let mut pins: Vec<(&str, String)> = pads
        .filter_map(|pad| {
            let name = pad.function.as_deref().unwrap_or("");
            let is_wanted = wanted
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&pad.number) || w.eq_ignore_ascii_case(name));
            if !wanted.is_empty() && !is_wanted {
                return None;
            }
            let about = [name, &pad.pin_type].into_iter().filter(|word| !word.is_empty());
            let about: String = about.map(|word| format!(" {word},")).collect();
            Some((
                &*pad.number,
                format!(
                    "- {}.{}{about} net {}",
                    part.reference(),
                    pad.number,
                    known.net_name(pad.net)
                ),
            ))
        })
        .collect();
    pins.sort_by(|a, b| by_name(a.0, b.0));
    pins.dedup();
    if pins.is_empty() {
        return "It has none of those pins.".to_owned();
    }
    let lines: Vec<String> = pins.into_iter().map(|(_, line)| line).collect();
    format!("Pins:\n{}", lines.join("\n"))
}
