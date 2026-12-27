//! What a symbol shows with one of its units, and what the texts of its pins stand for.

use ecad_model::*;

/// The pins a symbol shows with this unit. The number of a pin is its place in this list.
pub fn pins<'a>(sheet: &'a Sheet, symbol: &'a Symbol, unit: u32) -> impl Iterator<Item = &'a PinDef> {
    bodies(sheet, symbol, unit).flat_map(|u| &u.pins)
}

/// The drawings that make up a symbol with this unit.
pub fn bodies<'a>(sheet: &'a Sheet, symbol: &'a Symbol, unit: u32) -> impl Iterator<Item = &'a UnitDef> {
    let def = symbol.def.and_then(|d| sheet.library.get(d));
    let units = def.map_or(&[][..], |d| &d.units);
    units
        .iter()
        .filter(move |u| [0, unit].contains(&u.unit) && [0, symbol.body].contains(&u.body))
}

/// The value of a property, if it is there.
pub fn property<'a>(all: &'a [SchProperty], name: &str) -> Option<&'a str> {
    all.iter().find(|p| *p.name == *name).map(|p| &*p.text.text)
}

/// Pads that share one pin, `[1-3,5]`, each on its own. `None` when it is an ordinary number.
///
/// Ported from KiCad: common/string_utils.cpp, ExpandStackedPinNotation.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors.
pub fn stacked(number: &str) -> Option<Vec<String>> {
    let inner = number.strip_prefix('[')?.strip_suffix(']')?;
    let mut all = vec![];
    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((from, to)) = part.split_once('-') else {
            all.push(part.to_owned());
            continue;
        };
        let split = |s: &str| -> Option<(String, u32)> {
            let s = s.trim();
            let name = s.trim_end_matches(|c: char| c.is_ascii_digit());
            Some((name.to_owned(), s[name.len()..].parse().ok()?))
        };
        let ((a, from), (b, to)) = (split(from)?, split(to)?);
        // A damaged file must not fill the memory.
        if a != b || from > to || to - from > 1 << 16 {
            return None;
        }
        all.extend((from..=to).map(|n| format!("{a}{n}")));
    }
    (!all.is_empty()).then_some(all)
}

/// The letters of a unit: 1 is A, 26 is Z and 27 is AA.
// shortcut: always letters and no separator, take them from the project once the model has them.
pub fn unit_letters(mut unit: u32) -> String {
    let mut out = vec![];
    while unit > 0 {
        out.push(b'A' + ((unit - 1) % 26) as u8);
        unit = (unit - 1) / 26;
    }
    out.iter().rev().map(|&b| b as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_count_in_letters() {
        assert_eq!(
            [0, 1, 26, 27, 52, 703].map(unit_letters),
            ["", "A", "Z", "AA", "AZ", "AAA"]
        );
    }

    #[test]
    fn stacked_pads_are_told_apart() {
        assert_eq!(stacked("[1-3, 5,A7-A8]").unwrap(), ["1", "2", "3", "5", "A7", "A8"]);
        for not in ["1", "[]", "[A1-B2]", "[3-1]", "[1-x]", "[1-4000000000]"] {
            assert_eq!(stacked(not), None, "{not}");
        }
    }
}
