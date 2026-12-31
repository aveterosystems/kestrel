//! Reading what was asked for by name.

use ecad_model::Board;
use ecad_needs::{Marking, MarkingAbout, MarkingKind};

use super::{Lettering, OnSide, References, TextKind};
use crate::{Action, given::Given, names, words::listed};

/// How long the words of one text can be. Longer ones are for the documentation.
const LONGEST: usize = 80;
/// Letters are between these heights, in millimetres.
const HEIGHTS: std::ops::RangeInclusive<f64> = 0.5..=5.0;

pub(super) fn read(given: &Given) -> Result<Action, String> {
    let parts = given.names("parts")?.into_iter();
    let parts: Vec<u32> = parts
        .map(|name| names::part(given.board, name).map(|part| part as u32))
        .collect::<Result<_, _>>()?;
    let is_all = given.given["parts"].is_null();
    if parts.is_empty() && !is_all {
        return Err("parts is empty. Leave it out for all of them.".into());
    }
    let usual = Lettering::default();
    let kinds = given.names("kinds")?.into_iter();
    let kinds = kinds
        .map(|name| one_of("kinds", name, TextKind::ALL, TextKind::name))
        .collect::<Result<Vec<_>, _>>()?;
    let side = given
        .names("side")?
        .first()
        .map(|name| one_of("side", name, OnSide::ALL, OnSide::name));
    let references = given
        .names("references")?
        .first()
        .map(|name| one_of("references", name, References::ALL, References::name));
    let references = references.transpose()?.unwrap_or(match kinds.is_empty() {
        true => usual.references,
        false => References::Kept,
    });
    let height = match given.given["text_mm"].is_null() {
        true => None,
        false => Some(given.length("text_mm", 0, HEIGHTS)?),
    };
    Ok(Action::PlaceNames(Box::new(Lettering {
        parts: (!is_all).then_some(parts),
        references,
        kinds: if kinds.is_empty() { usual.kinds } else { kinds },
        height,
        side: side.transpose()?.unwrap_or_default(),
        texts: texts(given)?,
    })))
}

fn one_of<T: Copy>(
    key: &str,
    name: &str,
    all: impl IntoIterator<Item = T> + Clone,
    name_of: fn(T) -> &'static str,
) -> Result<T, String> {
    let found = all.clone().into_iter().find(|one| name_of(*one) == name);
    found.ok_or_else(|| {
        format!(
            "{key} can't be {name}. It takes {}.",
            listed(all.into_iter().map(name_of), 10)
        )
    })
}

fn texts(given: &Given) -> Result<Vec<(String, String)>, String> {
    let texts = &given.given["texts"];
    if texts.is_null() {
        return Ok(Vec::new());
    }
    let wrong = || "texts has to be names with words, such as {\"J1\": \"24 V 5 A max\"}.".to_owned();
    let all = texts.as_object().ok_or_else(wrong)?;
    let text = |(name, words): (&String, &serde_json::Value)| {
        let words = words.as_str().ok_or_else(wrong)?;
        Ok((name.clone(), words.trim().to_owned()))
    };
    all.iter().map(text).collect()
}

/// What words for something of this name are about, if they can be written.
pub(super) fn checked(board: &Board, name: &str, words: &str) -> Result<Marking, String> {
    match words.trim().chars().count() {
        count if count > LONGEST => Err(format!(
            "The text of {name} has {count} letters. {LONGEST} is the most."
        )),
        _ => subject(board, name),
    }
}

/// What a name such as `J1`, `J2.1`, `D3 mark`, `J1 warning` or `board` is about.
fn subject(board: &Board, name: &str) -> Result<Marking, String> {
    let marking = |kind, about| Marking {
        kind,
        about,
        words: String::new(),
    };
    if name == "board" {
        return Ok(marking(MarkingKind::Title, MarkingAbout::Board));
    }
    if let Some(part) = name.strip_suffix(" warning") {
        let part = names::part(board, part)?;
        return Ok(marking(MarkingKind::Warning, MarkingAbout::Part(part)));
    }
    let (kind, name) = match name.strip_suffix(" mark") {
        Some(name) => (MarkingKind::Mark, name),
        None => (MarkingKind::Pin, name),
    };
    let Err(why) = names::part(board, name).map(|_| ()) else {
        let part = names::part(board, name)?;
        // A mark stands at the pin the design gives, or at the first.
        let first = board.footprints[part].pads.first().map(|pad| pad.number.clone());
        return match (kind, first) {
            (MarkingKind::Mark, Some(pin)) => Ok(marking(kind, MarkingAbout::Pin(part, pin))),
            _ => Ok(marking(MarkingKind::Function, MarkingAbout::Part(part))),
        };
    };
    let (part, pin) = name.rsplit_once('.').ok_or(why)?;
    let part = names::part(board, part)?;
    match board.footprints[part].pads.iter().find(|pad| *pad.number == *pin) {
        Some(pad) => Ok(marking(kind, MarkingAbout::Pin(part, pad.number.clone()))),
        None => Err(format!("{} has no pin {pin}.", board.footprints[part].reference())),
    }
}
