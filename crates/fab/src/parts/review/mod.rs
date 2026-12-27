//! What to look at in the list before parts are ordered.
//!
//! Each line that is in doubt says why in a plain sentence. Only parts to be bought and fitted are looked at.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ecad_model::{Board, Footprint};
use ecad_text::Value;

use super::{
    column::{filled, first_filled, package},
    list::{PartsList, letters},
    names::{Meaning, Names},
};

/// How many different things a sentence names before it says how many more there are.
const NAMED: usize = 3;

/// What is in doubt about a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Review {
    /// The lines in doubt, by their place in the list, with a sentence for each doubt.
    pub doubts: BTreeMap<usize, Vec<String>>,
    /// No part of the design has a part number, which is said once and not of every line.
    pub has_no_numbers: bool,
}

/// What the checks look at in a part.
struct Bought {
    line: usize,
    reference: String,
    text: String,
    value: Value,
    /// The letters of the reference and the footprint. Parts of different kinds are never compared.
    kind: (String, String),
    /// The part number of the maker and those of the suppliers, by what the number is.
    numbers: BTreeMap<Meaning, String>,
}

impl Review {
    pub fn new(board: &Board, list: &PartsList) -> Self {
        let parts = bought(board, list);
        let has_no_numbers = !parts.is_empty() && parts.iter().all(|part| part.numbers.is_empty());
        let mut review = Self {
            has_no_numbers,
            ..Self::default()
        };
        if !has_no_numbers {
            review.without_number(&parts);
        }
        review.one_number_for_different_parts(&parts);
        review.like_parts(&parts);
        review
    }

    fn doubt(&mut self, line: usize, words: &str) {
        let doubts = self.doubts.entry(line).or_default();
        if doubts.iter().all(|other| other != words) {
            doubts.push(words.to_owned());
        }
    }

    fn doubt_all<'a>(&mut self, parts: impl IntoIterator<Item = &'a Bought>, words: &str) {
        let lines: BTreeSet<usize> = parts.into_iter().map(|part| part.line).collect();
        lines.into_iter().for_each(|line| self.doubt(line, words));
    }

    fn without_number(&mut self, parts: &[Bought]) {
        let mut lines: BTreeMap<usize, (Vec<&str>, usize)> = BTreeMap::new();
        for part in parts {
            let (without, all) = lines.entry(part.line).or_default();
            *all += 1;
            if part.numbers.is_empty() {
                without.push(&part.reference);
            }
        }
        for (line, (without, all)) in lines {
            if without.len() == all {
                self.doubt(line, "No part number.");
            } else if !without.is_empty() {
                self.doubt(line, &format!("No part number for {}.", listed(&without)));
            }
        }
    }

    /// The same number on parts with different values or footprints.
    fn one_number_for_different_parts(&mut self, parts: &[Bought]) {
        let mut told = BTreeSet::new();
        for meaning in Meaning::NUMBERS {
            for alike in by(parts, |part| Some(part.numbers.get(&meaning)?.to_lowercase())) {
                let is_other = |a: &Bought, b: &Bought| a.kind.1 != b.kind.1 || a.value != b.value;
                let mut different: Vec<&Bought> = vec![];
                for part in &alike {
                    if different.iter().all(|other| is_other(other, part)) {
                        different.push(part);
                    }
                }
                // When the maker's number is wrong, those of the suppliers often are as well.
                if different.len() > 1 && !alike.iter().all(|part| told.contains(&part.line)) {
                    told.extend(alike.iter().map(|part| part.line));
                    let mut lines = BTreeSet::new();
                    // The parts of a line say the same, so the first speaks for all.
                    for part in alike.iter().filter(|part| lines.insert(part.line)) {
                        let others = different.iter().filter(|other| is_other(other, part));
                        let number = &part.numbers[&meaning];
                        self.doubt(
                            part.line,
                            &format!("Same part number as {}: {number}.", others_than(part, others)),
                        );
                    }
                }
            }
        }
    }

    /// Parts of the same kind and value that have different numbers, or values that are written differently.
    fn like_parts(&mut self, parts: &[Bought]) {
        let kinds = by(parts, |part| {
            (!part.text.is_empty()).then(|| (part.kind.clone(), part.value.clone()))
        });
        for alike in kinds {
            let mut differ = false;
            for meaning in Meaning::NUMBERS {
                let mut numbers: Vec<&String> = vec![];
                for number in alike.iter().filter_map(|part| part.numbers.get(&meaning)) {
                    if numbers.iter().all(|other| !other.eq_ignore_ascii_case(number)) {
                        numbers.push(number);
                    }
                }
                // One word for it is enough, also when the numbers of the suppliers differ as well.
                if numbers.len() > 1 && !differ {
                    differ = true;
                    let (value, package) = (&alike[0].text, or_none(&alike[0].kind.1));
                    let words = format!("{value} in {package} has different part numbers: {}.", listed(&numbers));
                    let numbered = alike.iter().filter(|part| part.numbers.contains_key(&meaning));
                    self.doubt_all(numbered.copied(), &words);
                }
            }
            let mut ways: Vec<&str> = vec![];
            alike.iter().for_each(|part| {
                if !ways.contains(&part.text.as_str()) {
                    ways.push(&part.text);
                }
            });
            // With different numbers they are different parts, and that has been said.
            if ways.len() > 1 && !differ && alike[0].value.has_amount() {
                self.doubt_all(alike, &format!("The same value is written as {}.", listed(&ways)));
            }
        }
    }
}

/// The parts that are to be bought and fitted, in the order of the list.
fn bought(board: &Board, list: &PartsList) -> Vec<Bought> {
    let names = Names::of(board);
    let numbers = Meaning::NUMBERS.map(|meaning| (meaning, names.meaning(meaning)));
    let mut out = vec![];
    for (line, of_list) in list.lines.iter().enumerate().filter(|(_, line)| line.fitted) {
        for (index, reference) in of_list.parts.iter().zip(&of_list.references) {
            let Some(part) = board.footprints.get(*index as usize) else {
                continue;
            };
            let letters = letters(reference);
            let text = filled(part.value(), part, board).trim().to_owned();
            out.push(Bought {
                line,
                reference: reference.clone(),
                value: Value::read(&text, letters),
                kind: (letters.to_owned(), package(part).to_owned()),
                text,
                numbers: numbers_of(part, &numbers, board),
            });
        }
    }
    out
}

fn numbers_of(part: &Footprint, names: &[(Meaning, Vec<String>)], board: &Board) -> BTreeMap<Meaning, String> {
    let number = |(meaning, names): &(Meaning, Vec<String>)| {
        let text = filled(first_filled(part, names), part, board).trim().to_owned();
        (!is_blank(&text)).then_some((*meaning, text))
    };
    names.iter().filter_map(number).collect()
}

/// Whether a text stands in for a number that nobody has filled in.
fn is_blank(text: &str) -> bool {
    let word = text.to_lowercase();
    let is_word = ["n/a", "na", "tbd", "tba", "todo", "none", "null", "dnp", "dnf"].contains(&word.as_str());
    is_word || text.chars().all(|c| !c.is_alphanumeric())
}

/// The parts that have the same key, in the order they come in. Those without a key are left out.
fn by<K: std::hash::Hash + Eq>(parts: &[Bought], key: impl Fn(&Bought) -> Option<K>) -> Vec<Vec<&Bought>> {
    let (mut places, mut out): (HashMap<K, usize>, Vec<Vec<&Bought>>) = Default::default();
    for part in parts {
        let Some(key) = key(part) else {
            continue;
        };
        let place = *places.entry(key).or_insert(out.len());
        match out.get_mut(place) {
            Some(alike) => alike.push(part),
            None => out.push(vec![part]),
        }
    }
    out
}

/// The parts that one is unlike, with their footprints if those differ as well.
fn others_than<'a>(part: &Bought, others: impl Iterator<Item = &'a &'a Bought> + Clone) -> String {
    let name = |other: &&Bought| match others.clone().all(|other| other.kind.1 == part.kind.1) {
        true => or_none(&other.text).to_owned(),
        false => format!("{} in {}", or_none(&other.text), or_none(&other.kind.1)),
    };
    listed(&others.clone().map(name).collect::<Vec<_>>())
}

fn or_none(text: &str) -> &str {
    if text.is_empty() { "nothing" } else { text }
}

/// `A, B and C`, or `A, B, C and 4 more`.
fn listed(names: &[impl AsRef<str>]) -> String {
    let some: Vec<&str> = names.iter().take(NAMED).map(AsRef::as_ref).collect();
    let more = names.len() - some.len();
    match some.split_last() {
        _ if more > 0 => format!("{} and {more} more", some.join(", ")),
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => some.concat(),
    }
}

#[cfg(test)]
mod tests;
