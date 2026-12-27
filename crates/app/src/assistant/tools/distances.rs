//! `measure`: how far parts and pins are from each other.

use ecad_assist::{StepWords, Tool};
use ecad_model::{NetId, PadKind, Point};
use ecad_nets::is_ground;
use serde_json::{Value, json};

use super::{Answer, Known, given, steps::named, writing::trimmed};

pub(super) fn tool() -> Tool {
    Tool {
        name: "measure",
        about: "How far parts or pins are from another part or pin, in a straight line between the middles of their pads. \
                For parts it gives the closest pads on a net they share, such as a decoupling capacitor and the supply \
                pin it serves, and the closest pads of all.",
        takes: json!({
            "from": {
                "type": "array", "items": { "type": "string" },
                "description": "Parts or pins, such as C8 or C8.1.",
            },
            "to": { "type": "string", "description": "A part or a pin, such as U2 or U2.32." },
        }),
        needs: &["from", "to"],
        changes: false,
        words: StepWords {
            running: "Measuring",
            done: "Measured",
            failed: "Couldn't measure",
            what: |given| format!("{} to {}", named(given, "from", "parts"), named(given, "to", "a part")),
        },
    }
}

/// A pad on the board.
struct End {
    name: String,
    net: NetId,
    at: Point,
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    if !known.design.has_board {
        return Err("There is no board yet, so nothing has a place.".to_owned());
    }
    let to = given["to"].as_str().unwrap_or_default();
    let there = ends(known, to)?;
    let from = given::names(given, "from");
    if from.is_empty() {
        return Err("Say what to measure from, such as C8.".to_owned());
    }
    let mut out = vec![];
    for name in &from {
        let here = ends(known, name)?;
        out.push(between(known, (name, &here), (to, &there)));
    }
    Ok(Answer::new(out.join("\n")))
}

/// The pads of a part, or of one of its pins.
fn ends(known: &Known, name: &str) -> Result<Vec<End>, String> {
    // A reference may have a dot of its own.
    let (part, pin) = match known.design.facts.part_of.contains_key(name) {
        true => (name, None),
        false => name
            .rsplit_once('.')
            .map_or((name, None), |(part, pin)| (part, Some(pin))),
    };
    let part = &known.design.board.footprints[known.part(part)?];
    let pads = part.pads.iter().filter(|pad| pad.kind != PadKind::Unplated);
    let pads = pads.filter(|pad| pin.is_none_or(|pin| pin.eq_ignore_ascii_case(&pad.number)));
    let ends: Vec<End> = pads
        .map(|pad| End {
            name: format!("{}.{}", part.reference(), pad.number),
            net: pad.net,
            at: part.place.apply(pad.at),
        })
        .collect();
    match ends.is_empty() {
        true => Err(format!(
            "There is no pin {name}. Use read_parts for the pins of a part."
        )),
        false => Ok(ends),
    }
}

fn between(known: &Known, (from, here): (&str, &[End]), (to, there): (&str, &[End])) -> String {
    let nearest = |fits: &dyn Fn(&End, &End) -> bool| {
        let pairs = here.iter().flat_map(|a| there.iter().map(move |b| (a, b)));
        let far = |(a, b): &(&End, &End)| a.at.distance(b.at);
        let found = pairs
            .filter(|(a, b)| fits(a, b))
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        found.map(|pair| (pair.0, pair.1, far(&pair)))
    };
    let shares = |ground: bool| {
        nearest(&|a, b| a.net == b.net && a.net != NetId::NONE && is_ground(&known.whole_name(a.net)) == ground)
    };
    let say = |(a, b, far): (&End, &End, f64), what: &str| {
        format!("{} mm from {} to {}{what}", trimmed(far / 1e6, 2), a.name, b.name)
    };
    let on = |found: (&End, &End, f64)| {
        let net = format!(" on {}", known.net_name(found.0.net));
        say(found, &net)
    };
    let nearest = nearest(&|_, _| true).map(|found| say(found, ", the closest pads"));
    let all: Vec<String> = [shares(false).map(on), shares(true).map(on), nearest]
        .into_iter()
        .flatten()
        .collect();
    format!("{from} to {to}: {}", all.join("; "))
}
