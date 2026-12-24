//! Symbols and footprints against their libraries.
//!
//! Ported from KiCad: ERC_TESTER::TestLibSymbolIssues, TestFootprintLinkIssues and
//! TestFootprintFilters of eeschema/erc/erc.cpp.
//! Copyright (C) 2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Owner, property};

use super::checker::Checker;
use super::symbol_copies::{FILTERS, difference, repeats_a_number};
use super::{Kind, Spot};

pub(super) fn check(c: &mut Checker, libraries: Option<&Libraries>) {
    for instance in c.first_uses() {
        for symbol in 0..c.sheet(instance as u32).symbols.len() {
            check_filters(c, instance as u32, symbol);
        }
    }
    let Some(libraries) = libraries else { return };
    for instance in c.first_uses() {
        check_symbols(c, instance as u32, &libraries.symbols);
        check_footprints(c, instance as u32, &libraries.footprints);
    }
}

fn check_symbols(c: &mut Checker, instance: u32, libraries: &BTreeMap<Arc<str>, Library<SymbolDef>>) {
    let sheet = c.sheet(instance);
    // Most symbols are there many times, and one comparison does for all.
    let mut differences: HashMap<(&str, usize), Option<String>> = HashMap::new();
    for (i, symbol) in sheet.symbols.iter().enumerate() {
        let Some(def) = symbol.def else { continue };
        let def = sheet.library[def].plain.unwrap_or(def);
        let library = library_of(&symbol.id);
        let spot = (instance, Item::Symbol(i as u32));
        let original = match found(libraries.get(library), &symbol.id, "symbol") {
            Ok(Some(original)) => original,
            Ok(None) => continue,
            Err(text) => {
                c.report(Kind::LibSymbolIssues, vec![spot], text);
                continue;
            }
        };
        let compare = || {
            let copy = &sheet.library[def];
            let clear = copy.same_numbers_join || !repeats_a_number(copy);
            clear.then(|| difference(original, copy)).flatten()
        };
        if let Some(what) = differences.entry((&symbol.id, def)).or_insert_with(compare) {
            let text = format!("{} is not as its library has it: {what} differs.", symbol.id);
            c.report(Kind::LibSymbolMismatch, vec![spot], text);
        }
    }
}

fn check_footprints(c: &mut Checker, instance: u32, libraries: &BTreeMap<Arc<str>, Library<()>>) {
    for i in 0..c.sheet(instance).symbols.len() {
        let footprint = footprint(c, instance, i);
        if footprint.is_empty() {
            continue;
        }
        let library = libraries.get(library_of(&footprint));
        if let Err(text) = found(library, &footprint, "footprint") {
            let spot: Spot = (instance, Item::Symbol(i as u32));
            c.report(Kind::FootprintLinkIssues, vec![spot], text);
        }
    }
}

/// What a library has by a name, or what is wrong with it. `Ok(None)` when nobody can tell.
fn found<'l, T>(held: Option<&'l Library<T>>, id: &str, what: &str) -> Result<Option<&'l T>, String> {
    let (library, name) = id.split_once(':').unwrap_or(("", id));
    match held {
        None if library.is_empty() => Err(format!("The {what} {name} is of no library.")),
        None => Err(format!("The project has no {what} library {library}.")),
        Some(Library::Off) => Err(format!("The {what} library {library} is switched off.")),
        Some(Library::Missing(path)) => Err(format!("The {what} library {library} is not at {path}.")),
        Some(Library::Unknown) => Ok(None),
        Some(Library::Read(all)) => match all.get(name) {
            Some(held) => Ok(Some(held)),
            None => Err(format!("The {what} library {library} has no {name}.")),
        },
    }
}

fn library_of(id: &str) -> &str {
    id.split_once(':').map_or("", |(library, _)| library)
}

/// The footprint of a symbol as it is shown.
fn footprint(c: &Checker, instance: u32, symbol: usize) -> String {
    let page = &c.pages[instance as usize];
    let text = property(&page.sheet().symbols[symbol].properties, "Footprint").unwrap_or("");
    page.shown(Owner::Symbol(symbol), text).trim().to_owned()
}

/// Checks a footprint against the patterns its symbol has for them.
fn check_filters(c: &mut Checker, instance: u32, symbol: usize) {
    let sheet = c.sheet(instance);
    let Some(def) = sheet.symbols[symbol].def else { return };
    let filters = property(&sheet.library[def].properties, FILTERS).unwrap_or("");
    let footprint = footprint(c, instance, symbol);
    if filters.trim().is_empty() || !c.wants(Kind::FootprintFilter) {
        return;
    }
    if !fits_filters(filters.split_whitespace(), &footprint) {
        let text = format!("Footprint {footprint} does not fit the filters of the symbol: {filters}.");
        let spot = (instance, Item::Symbol(symbol as u32));
        c.report(Kind::FootprintFilter, vec![spot], text);
    }
}

/// Whether a footprint fits one of the patterns of a symbol, or there are none. Those with a colon
/// are for the library and the name, and the others for the name alone.
pub(crate) fn fits_filters<'f>(filters: impl Iterator<Item = &'f str>, footprint: &str) -> bool {
    let whole = footprint.to_lowercase();
    let name = whole.rsplit(':').next().unwrap_or(&whole);
    let fits = |filter: &str| {
        let filter = filter.to_lowercase();
        matches(&filter, if filter.contains(':') { &whole } else { name })
    };
    let mut filters = filters.peekable();
    filters.peek().is_none() || filters.any(fits)
}

/// Whether a text fits a pattern, in which `*` is anything and `?` is one letter.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // The last star, and where the text went on after it.
    let mut star = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(&c) if c == '?' || c == text[t] => (p, t) = (p + 1, t + 1),
            _ => {
                let Some((at, from)) = star else { return false };
                star = Some((at, from + 1));
                (p, t) = (at + 1, from + 1);
            }
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn patterns_fit_as_file_names_do() {
        for (pattern, text, fits) in [
            ("r_*", "r_0603", true),
            ("r_*", "c_0603", false),
            ("*soic*3.9*", "x_soic-8_3.9x4.9", true),
            ("so?c-8", "soic-8", true),
            ("so?c-8", "soic-80", false),
            ("*", "", true),
            ("", "a", false),
        ] {
            assert_eq!(matches(pattern, text), fits, "{pattern} {text}");
        }
    }
}
