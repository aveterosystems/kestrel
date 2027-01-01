//! `read_parts`: all that is known of some parts, with their pins.

use ecad_actions::{kept_clear::of_part, standing::Standing};
use ecad_assist::{StepWords, Tool};
use ecad_model::{Footprint, NetId, Pad, PadKind, Side, Symbol};
use ecad_nets::property;
use ecad_rules::shape::pad_centre;
use serde_json::{Value, json};

use super::{Answer, Known, given, steps::named, writing::listed};
use crate::design::{
    join::drawn_pads,
    names::{by_name, footprint_name},
};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_parts",
        about: "Everything known of the parts named: value, footprint, fields, sheet, place, how far it reaches, \
                which way it opens, and the name, type, net and place of each pin.",
        takes: json!({
            "parts": { "type": "array", "items": { "type": "string" }, "description": "References, such as U3." },
            "pins": {
                "type": "array", "items": { "type": "string" },
                "description": "Only these pins, by number or name.",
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
        let part = known.part(name).map(|part| &*known.design.board.footprints[part]);
        let symbol = known.symbol(name).filter(|_| known.design.has_board);
        match (part, symbol) {
            (Err(why), None) => Err(why),
            (Ok(part), None) => {
                let words = about(known, name, &Words::of_part(part), Some(part));
                Ok(format!("{words}\n{}", its_pins(known, name, &part.pads, &pins)))
            }
            (part, Some(symbol)) => {
                let (part, words) = (part.ok(), Words::of_symbol(symbol));
                let pads = drawn_pads(&known.design, name);
                let mut out = vec![about(known, name, &words, part), its_pins(known, name, &pads, &pins)];
                out.extend(behind(known, &words, &pads, part));
                Ok(out.join("\n"))
            }
        }
    };
    let all: Result<Vec<String>, String> = names.iter().map(one).collect();
    Ok(Answer::new(all?.join("\n\n")))
}

/// What a part says of itself, on its sheet or on the board.
struct Words<'a> {
    value: &'a str,
    footprint: &'a str,
    description: &'a str,
    fields: Vec<(&'a str, &'a str)>,
}

impl<'a> Words<'a> {
    fn of_part(part: &'a Footprint) -> Self {
        Self {
            value: part.value(),
            footprint: &part.library,
            description: part.description.as_deref().unwrap_or(""),
            fields: part.properties.iter().map(|f| (&*f.name, &*f.value)).collect(),
        }
    }

    fn of_symbol(symbol: &'a Symbol) -> Self {
        let text = |name| property(&symbol.properties, name).unwrap_or("");
        Self {
            value: text("Value"),
            footprint: text("Footprint"),
            description: text("Description"),
            fields: symbol.properties.iter().map(|f| (&*f.name, &*f.text.text)).collect(),
        }
    }
}

/// How the board differs from the schematic, which is what it will be once the user updates it.
fn behind(known: &Known, words: &Words, drawn: &[Pad], part: Option<&Footprint>) -> Option<String> {
    let Some(part) = part else {
        return Some("It isn't on the board yet.".to_owned());
    };
    let was = Words::of_part(part);
    let mut other = Vec::new();
    if was.value != words.value {
        other.push(format!("value {}", was.value));
    }
    if was.footprint != words.footprint && !words.footprint.is_empty() {
        other.push(format!("footprint {}", footprint_name(was.footprint)));
    }
    let net = |pad: &Pad| known.whole_name(pad.net);
    let moved = part.pads.iter().filter(|pad| {
        let pin = drawn.iter().find(|pin| pin.number == pad.number);
        pin.is_some_and(|pin| net(pin) != net(pad) && pin.net != NetId::NONE)
    });
    other.extend(moved.map(|pad| format!("pin {} on {}", pad.number, known.net_name(pad.net))));
    other.dedup();
    (!other.is_empty()).then(|| format!("The board isn't updated yet. It has {}.", listed(other, 20)))
}

/// `part` is what the board has, if it has it.
fn about(known: &Known, name: &str, words: &Words, part: Option<&Footprint>) -> String {
    let design = &known.design;
    let mut out = vec![format!(
        "{name}: {}, footprint {}",
        words.value,
        footprint_name(words.footprint)
    )];
    if !words.description.is_empty() {
        out.push(format!("Description: {}", words.description));
    }
    let said = ["Reference", "Value", "Footprint", "Description"];
    let fields = words.fields.iter();
    let fields = fields.filter(|(name, value)| !said.contains(name) && !value.is_empty() && *value != "~");
    let fields: Vec<String> = fields.map(|(name, value)| format!("{name}: {value}")).collect();
    if !fields.is_empty() {
        out.push(format!("Fields: {}", listed(fields, 40)));
    }
    if let Some(uses) = design.facts.symbols.get(name) {
        let sheets = uses.iter().map(|(sheet, _)| design.sheet_name(*sheet));
        out.push(format!("Sheet: {}", listed(sheets, 10)));
    }
    let Some(part) = part else {
        return out.join("\n");
    };
    if design.has_board {
        let side = if part.side == Side::Bottom { "bottom" } else { "top" };
        out.push(format!(
            "On the {side} at {}, turned {}°",
            known.at(part.place.at),
            part.place.angle
        ));
        let at = design
            .board
            .footprints
            .iter()
            .position(|other| std::ptr::eq(&**other, part));
        let standing = at.and_then(|at| Standing::of(&design.board, at as u32));
        out.extend(standing.map(|standing| standing.in_words()));
        let areas = at.map_or(Vec::new(), |at| of_part(&design.board, at as u32));
        out.extend(areas.iter().map(|area| area.in_words(&design.board)));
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

/// Such as ", at x 12.35, y 40.10 mm": where the pads of a pin are on the board. Nothing for one that isn't there yet.
fn places(known: &Known, part: &str, pin: &str) -> String {
    let Some(part) = known.part(part).ok().filter(|_| known.design.has_board) else {
        return String::new();
    };
    let part = &known.design.board.footprints[part];
    let its = part
        .pads
        .iter()
        .filter(|pad| *pad.number == *pin && pad.net != NetId::NONE);
    let places: Vec<String> = its.map(|pad| known.at(pad_centre(pad, &part.place))).collect();
    match places.is_empty() {
        true => String::new(),
        false => format!(", at {}", listed(places, 3)),
    }
}

/// One line for each pin, although it may have several pads.
fn its_pins(known: &Known, part: &str, pads: &[Pad], wanted: &[String]) -> String {
    let pads = pads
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
            let places = places(known, part, &pad.number);
            Some((
                &*pad.number,
                format!("- {part}.{}{about} net {}{places}", pad.number, known.net_name(pad.net)),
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
