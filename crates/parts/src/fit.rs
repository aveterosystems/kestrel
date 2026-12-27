//! The footprints that a symbol can have.
//!
//! How patterns are matched is ported from KiCad's `common/footprint_filter.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use crate::{Index, SymbolEntry};

/// The size of resistors, capacitors and the like that most boards use, for symbols that suit any size.
const USUAL_SIZE: &str = "_0603_1608Metric";
/// How far apart the rows of most sockets are.
const USUAL_WIDTH: &str = "_W7.62mm";
/// The end of the names of plain headers, which most connectors without a maker are.
const USUAL_PITCH: &str = "_P2.54mm_Vertical";

/// The footprints that suit a symbol as library and name, the likeliest first: the one it names, then those that
/// `used` says the project has already, then those that fit its patterns and have a pad for each pin, with those that
/// have the fewest other pads in front. For a symbol without patterns, all that have just its pins.
pub fn footprints_for(index: &Index, symbol: &SymbolEntry, used: &[&str]) -> Vec<String> {
    let patterns: Vec<_> = symbol.filters.split_whitespace().map(str::to_lowercase).collect();
    let pins: HashSet<_> = symbol.pins.split(' ').filter(|pin| !pin.is_empty()).collect();
    if patterns.is_empty() && !symbol.footprint.is_empty() {
        return vec![symbol.footprint.to_string()];
    }
    let mut fits = Vec::new();
    for library in &index.footprints {
        for footprint in library.footprints.iter() {
            // Most symbols name the usual package first.
            let pattern = || {
                let name = footprint.name.to_lowercase();
                let whole = || format!("{}:{name}", library.name.to_lowercase());
                patterns.iter().position(|pattern| match pattern.contains(':') {
                    true => matches(pattern, &whole()),
                    false => matches(pattern, &name),
                })
            };
            let pattern = if patterns.is_empty() { Some(0) } else { pattern() };
            let Some(pattern) = pattern else { continue };
            let pads: HashSet<_> = footprint.pads.split(' ').filter(|pad| !pad.is_empty()).collect();
            let more = pads.len().saturating_sub(pins.len());
            if pins.is_subset(&pads) && !(patterns.is_empty() && (more > 0 || pins.is_empty())) {
                fits.push((more, pattern, library.id(footprint)));
            }
        }
    }
    fits.retain(|(_, _, id)| *id != *symbol.footprint);
    fits.sort_by_key(|(more, pattern, id)| {
        (
            !used.contains(&&**id),
            *more,
            !(id.ends_with(USUAL_SIZE) || (id.contains(":PinHeader_") && id.ends_with(USUAL_PITCH))),
            *pattern,
            !id.ends_with(USUAL_WIDTH),
        )
    });
    let mut fits: Vec<_> = fits.into_iter().map(|(_, _, id)| id).collect();
    if !symbol.footprint.is_empty() {
        fits.insert(0, symbol.footprint.to_string());
    }
    fits
}

/// Whether a text fits a pattern in which `*` stands for anything and `?` for one letter.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<_>, Vec<_>) = (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // Where to go back to when what follows the last star does not fit.
    let mut star = None;
    while t < text.len() {
        if pattern.get(p) == Some(&'*') {
            star = Some((p, t));
            p += 1;
        } else if pattern.get(p).is_some_and(|c| *c == '?' || *c == text[t]) {
            (p, t) = (p + 1, t + 1);
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            (p, t) = (at + 1, from + 1);
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FootprintEntry, FootprintLibrary};

    #[test]
    fn stars_and_question_marks_stand_for_what_kicad_says() {
        let fits = ["soic*3.9x4.9mm*p1.27mm*", "r_*", "*", "to?220*", "dip*w7.62mm*"];
        let names = ["soic-8_3.9x4.9mm_p1.27mm", "r_0603", "", "to-220-3", "dip-8_w7.62mm"];
        for (pattern, name) in fits.iter().zip(names) {
            assert!(matches(pattern, name), "{pattern} {name}");
        }
        for (pattern, name) in [("r_*", "cr_1"), ("to?220", "to220"), ("a*b", "abc"), ("", "a")] {
            assert!(!matches(pattern, name), "{pattern} {name}");
        }
    }

    #[test]
    fn own_and_used_footprints_come_first_and_all_have_the_pins() {
        let entry = |name: &str, pads: &str| FootprintEntry {
            name: name.into(),
            pads: pads.into(),
            ..Default::default()
        };
        let library = FootprintLibrary {
            name: "L".into(),
            path: "".into(),
            footprints: vec![
                entry("R_0201", "1 2"),
                entry("R_0603_1608Metric", "1 2"),
                entry("R_one", "1"),
                entry("R_big", "1 2 MP"),
                entry("X", "1 2"),
            ]
            .into(),
        };
        let index = Index {
            footprints: vec![library],
            ..Default::default()
        };
        let mut symbol = SymbolEntry {
            filters: "R_*".into(),
            pins: "1 2".into(),
            ..Default::default()
        };
        let fits = |symbol: &SymbolEntry, used: &[&str]| footprints_for(&index, symbol, used).join(" ");
        assert_eq!(fits(&symbol, &[]), "L:R_0603_1608Metric L:R_0201 L:R_big");
        assert_eq!(fits(&symbol, &["L:R_big"]), "L:R_big L:R_0603_1608Metric L:R_0201");
        // A pad more is less likely than the pattern that comes last.
        symbol.filters = "R_b* X R_0*".into();
        assert_eq!(fits(&symbol, &[]), "L:R_0603_1608Metric L:X L:R_0201 L:R_big");
        symbol.filters = "R_*".into();
        symbol.footprint = "M:own".into();
        assert!(fits(&symbol, &["L:R_big"]).starts_with("M:own L:R_big"));
        symbol.filters = "".into();
        assert_eq!(fits(&symbol, &[]), "M:own");
        symbol.footprint = "".into();
        assert_eq!(fits(&symbol, &[]), "L:R_0603_1608Metric L:R_0201 L:X");
    }
}
