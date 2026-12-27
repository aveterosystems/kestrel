//! What is known of a pin.

use std::collections::{BTreeMap, HashSet};

use ecad_model::PinKind;
use serde::{Deserialize, Serialize};

use super::kind::{self, by_name, is_ground, is_supply};

/// One pin of a datasheet's table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pin {
    /// The pad it is on, or several for one pin: `3`, `B2`, `3, 8, 9` or `4-7`.
    #[serde(deserialize_with = "number")]
    pub number: String,
    /// A bar over it is written `~{CS}`. `CS#` and `/CS` become that.
    pub name: String,
    /// `None` goes by the name.
    #[serde(with = "kind::written")]
    pub kind: Option<PinKind>,
    /// Pins of one group stand together.
    pub group: String,
    /// The unit it is in, for parts of several units. Those without one, such as supplies, get a unit of their own.
    pub unit: String,
    /// `None` goes by what it does.
    pub side: Option<Side>,
}

/// A side of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The most pins that a symbol is made with. The largest packages have about 3,000.
const MOST: usize = 5_000;

/// A pin once everything is known.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Known {
    pub numbers: Vec<String>,
    pub name: String,
    pub kind: PinKind,
    pub group: String,
    pub side: Option<Side>,
}

/// The most numbers, or runs of them, on one pin. A supply with more has another pin of the same name.
const STACK: usize = 8;

impl Known {
    /// Several numbers as KiCad 10 writes them for one pin.
    pub fn number(&self) -> String {
        stack(&self.numbers)
    }

    /// The numbers one by one, with those that follow each other as one, such as `4-9`. Each has a line of its own
    /// beside the pin.
    pub fn lines(&self) -> Vec<String> {
        runs(&self.numbers)
    }

    /// As several pins if there are too many numbers for one.
    fn split(self) -> Vec<Self> {
        let lines = self.lines();
        if lines.len() <= STACK {
            return vec![self];
        }
        let part = |lines: &[String]| Self {
            numbers: ecad_nets::stacked(&format!("[{}]", lines.join(","))).unwrap_or_default(),
            ..self.clone()
        };
        lines.chunks(STACK).map(part).collect()
    }
}

/// The number of a pin that is on these pads, such as `3` or `[3,8,9]`.
pub(super) fn stack(numbers: &[String]) -> String {
    match &runs(numbers)[..] {
        [one] if !one.contains('-') => one.clone(),
        several => format!("[{}]", several.join(",")),
    }
}

/// Counted up, with five or more that follow each other as one run. Fewer are shorter one over the other.
fn runs(numbers: &[String]) -> Vec<String> {
    let split = |text: &str| {
        let letters = text.trim_end_matches(|c: char| c.is_ascii_digit());
        (letters.to_owned(), text[letters.len()..].parse::<u32>().unwrap_or(0))
    };
    let mut all: Vec<_> = numbers.iter().map(|number| (split(number), number)).collect();
    all.sort_by_key(|((letters, count), _)| (letters.len(), letters.clone(), *count));
    let follows = |a: &((String, u32), &String), b: &((String, u32), &String)| {
        // `07` isn't what counting on from `6` gives.
        a.0.0 == b.0.0
            && a.0.1.checked_add(1) == Some(b.0.1)
            && [a, b].iter().all(|n| *n.1 == format!("{}{}", n.0.0, n.0.1))
    };
    let mut lines = vec![];
    for run in all.chunk_by(follows) {
        match run {
            [first, _, _, _, .., last] => lines.push(format!("{}-{}", first.1, last.1)),
            few => lines.extend(few.iter().map(|(_, number)| (*number).clone())),
        }
    }
    lines
}

/// The pins of each unit, in the order of the units. Checks that no number is used twice.
pub(super) fn by_unit(pins: &[Pin], notes: &mut Vec<String>) -> Result<Vec<Vec<Known>>, String> {
    if pins.is_empty() {
        return Err("The symbol has no pins.".into());
    }
    let mut seen = HashSet::new();
    let mut units = BTreeMap::<(bool, u32, String), Vec<Known>>::new();
    let mut unknown = vec![];
    for pin in pins {
        let known = known(pin, &mut unknown)?;
        for number in &known.numbers {
            if !seen.insert(number.clone()) {
                return Err(format!("Pin {number} is there twice."));
            }
        }
        if seen.len() > MOST {
            return Err(format!("A symbol can have at most {MOST} pins."));
        }
        let unit = pin.unit.trim().to_uppercase();
        // `10` comes after `9`. The unit of what has none is the last.
        let place = (unit.is_empty(), unit.parse().unwrap_or(0), unit);
        join(units.entry(place).or_default(), known);
    }
    if !unknown.is_empty() {
        notes.push(format!(
            "What {} {} isn't known: left unspecified.",
            unknown.join(", "),
            if unknown.len() == 1 { "does" } else { "do" }
        ));
    }
    let split = |pins: Vec<Known>| pins.into_iter().flat_map(Known::split).collect();
    Ok(units.into_values().map(split).collect())
}

fn known(pin: &Pin, unknown: &mut Vec<String>) -> Result<Known, String> {
    let numbers = numbers(&pin.number)?;
    let name = match pin.name.trim() {
        "" => "~".to_owned(),
        name => barred(name),
    };
    let kind = pin.kind.or_else(|| by_name(&name)).unwrap_or_else(|| {
        unknown.push(format!("pin {}", numbers[0]));
        PinKind::Unspecified
    });
    Ok(Known {
        numbers,
        name,
        kind,
        group: pin.group.trim().to_owned(),
        side: pin.side,
    })
}

/// Adds a pin, on the one that it is a part of if it is one more of the same supply: KLC S4.3.
fn join(pins: &mut Vec<Known>, pin: Known) {
    // KiCad's libraries have the others of a supply as passive pins.
    let is_supply = match pin.kind {
        PinKind::PowerIn | PinKind::PowerOut => true,
        PinKind::Passive => is_ground(&pin.name) || is_supply(&pin.name),
        _ => false,
    };
    let same = |other: &&mut Known| {
        is_supply && other.name == pin.name && (other.kind == pin.kind || pin.kind == PinKind::Passive)
    };
    match pins.iter_mut().find(same) {
        Some(other) => other.numbers.extend(pin.numbers),
        None => pins.push(pin),
    }
}

/// The pads of a pin: one, or several as `3, 8, 9` and `4-7`.
pub(super) fn numbers(text: &str) -> Result<Vec<String>, String> {
    let text = text.trim().trim_start_matches('[').trim_end_matches(']');
    let listed = text.replace([';', ' '], ",").replace(['–', '—'], "-");
    let numbers = match listed.contains([',', '-']) {
        true => ecad_nets::stacked(&format!("[{listed}]")),
        false => Some(vec![listed]),
    };
    let numbers = numbers.filter(|all| all.iter().all(|one| !one.is_empty() && !one.contains(['"', '[', ']'])));
    numbers.ok_or_else(|| match text {
        "" => "A pin has no number.".into(),
        _ => format!("Couldn't read the pin number “{text}”. Write 3, B2, 3,8,9 or 4-7."),
    })
}

/// A name that is active low the way datasheets write it, with the bar that KiCad draws.
fn barred(name: &str) -> String {
    let plain = name.strip_suffix('#').or_else(|| name.strip_prefix(['/', '!']));
    match plain.filter(|plain| !plain.is_empty() && !plain.contains(['/', '#', '{'])) {
        Some(plain) => format!("~{{{plain}}}"),
        None => name.to_owned(),
    }
}

/// Takes a number as well as a text.
fn number<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Number(u32),
        Text(String),
    }
    Ok(match Written::deserialize(from)? {
        Written::Number(number) => number.to_string(),
        Written::Text(text) => text,
    })
}
