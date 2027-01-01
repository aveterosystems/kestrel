//! Models read from the Value of resistors, capacitors, inductors and sources that have none.
//!
//! Ported from KiCad: eeschema/sim/sim_model.cpp, SIM_MODEL::InferSimModel.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! `4k7` is 4.7 kΩ and `3,300u` is 3300 µF; anything that is not such a value is taken as an
//! expression. Values use `.` for the decimal point, as KiCad decided.

use super::Fields;
use super::ratings::without_ratings;

/// Fills in the device, type, parameters and pins of a two-pin part that the Value describes.
pub(super) fn infer(fields: &mut Fields, pins: &[String]) {
    let [first, second] = pins else { return };
    let prefix = fields.prefix().to_owned();
    let starts = |letters: &[char]| prefix.starts_with(letters);
    let bare =
        fields.library.is_empty() && fields.name.is_empty() && fields.device.is_empty() && fields.kind.is_empty();
    let has_value = !fields.value.is_empty();
    let passive = ["R", "L", "C"].contains(&&*fields.device) && fields.kind.is_empty();
    if passive || (bare && has_value && starts(&['R', 'L', 'C'])) {
        if fields.params.is_empty() && !passive_params(fields, &prefix) {
            return;
        }
    } else {
        let source = ["V", "I"].contains(&&*fields.device) && ["", "DC"].contains(&&*fields.kind);
        if !(source || (bare && has_value && starts(&['V', 'I']))) {
            return;
        }
        if has_value && !source_params(fields) {
            return;
        }
        if fields.kind.is_empty() {
            fields.kind = "DC".into();
        }
    }
    if fields.device.is_empty() {
        fields.device = prefix.chars().next().map(String::from).unwrap_or_default();
    }
    if fields.pins.is_empty() {
        fields.pins = format!("{first}=+ {second}=-");
    }
    fields.inferred = true;
}

/// `r="4.7k"` from `4k7`, or an expression. False when the Value cannot be a number either way.
fn passive_params(fields: &mut Fields, prefix: &str) -> bool {
    let letter = prefix
        .chars()
        .next()
        .map_or(String::new(), |c| c.to_lowercase().collect());
    match passive_number(&fields.value) {
        Some(Some(number)) => fields.params = format!("{letter}=\"{number}\""),
        Some(None) => return false,
        None => {
            fields.kind = "=".into();
            fields.params = format!("{letter}=\"{}\"", without_ratings(&fields.value));
        }
    }
    true
}

/// The number of a resistor, capacitor or inductor, as [`ideal`] gives it, without what follows it.
pub(super) fn passive_number(value: &str) -> Option<Option<String>> {
    let read = |value: &str| ideal(value, &['f', 'F', 'h', 'H', 'Ω', 'Ω', 'r', 'R'], &["ohm"]);
    read(value).or_else(|| read(without_ratings(value)))
}

/// `dc="5"` from `5V` or `DC 5`, and `ac="1"` from `AC 1`, before what `Sim.Params` has.
fn source_params(fields: &mut Fields) -> bool {
    let (param, value) = match fields.value.strip_prefix("DC ") {
        Some(rest) => ("dc", rest.to_owned()),
        None => match fields.value.strip_prefix("AC ") {
            Some(rest) => ("ac", rest.to_owned()),
            None => ("dc", fields.value.clone()),
        },
    };
    let number = match ideal(&value, &['v', 'V', 'a', 'A'], &[]) {
        Some(Some(number)) => number,
        Some(None) => return false,
        None => value,
    };
    fields.params = format!("{param}=\"{number}\" {}", fields.params);
    true
}

/// The number of a value such as `4k7`, `10uF` or `3,300`, in SI notation. `None` when it is no
/// such value, `Some(None)` when it looks like one but its separators make no sense.
fn ideal(value: &str, units: &[char], words: &[&str]) -> Option<Option<String>> {
    let digits_end = value
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, ',' | '.' | ' ')))
        .unwrap_or(value.len());
    let (mantissa, rest) = value.split_at(digits_end);
    if mantissa.is_empty() {
        return None;
    }
    let (exponent, rest) = exponent_at(rest);
    let rest = strip_unit(rest, units, words);
    let fraction_end = rest
        .find(|c: char| !(matches!(c, '-' | ' ') || ('1'..='9').contains(&c)))
        .unwrap_or(rest.len());
    let (fraction, rest) = rest.split_at(fraction_end);
    if !strip_unit(rest, units, words).is_empty() {
        return None;
    }
    let Some(mantissa) = separators(mantissa) else {
        return Some(None);
    };
    let exponent = match exponent {
        "µ" | "μ" => "u",
        e if e.eq_ignore_ascii_case("meg") => "M",
        e => e,
    };
    Some(Some(if mantissa.contains('.') || fraction.is_empty() {
        format!("{mantissa}{exponent}")
    } else {
        format!("{mantissa}.{fraction}{exponent}")
    }))
}

/// An SI prefix at the start of the text, and what follows it.
fn exponent_at(text: &str) -> (&str, &str) {
    if text.starts_with('M') && text.get(1..3).is_some_and(|e| e.eq_ignore_ascii_case("eg")) {
        return text.split_at(3);
    }
    match text.chars().next() {
        Some(c) if "fFpPnNuUmMkKgGtTμµ ".contains(c) => text.split_at(c.len_utf8()),
        _ => ("", text),
    }
}

fn strip_unit<'a>(text: &'a str, units: &[char], words: &[&str]) -> &'a str {
    if let Some(word) = words.iter().find(|w| text.starts_with(**w)) {
        return &text[word.len()..];
    }
    match text.chars().next() {
        Some(c) if units.contains(&c) => &text[c.len_utf8()..],
        _ => text,
    }
}

/// Takes thousands separators out and leaves `.` as the decimal point. `None` when they cannot be
/// told apart, as in `1.2.3`.
fn separators(mantissa: &str) -> Option<String> {
    let mantissa: String = mantissa.chars().filter(|c| *c != ' ').collect();
    let chars: Vec<char> = mantissa.chars().collect();
    let (mut decimal, mut thousands, mut ambiguous) = (None, None, None);
    let (mut decimal_found, mut thousands_found) = (false, false);
    let mut digits = 0;
    for at in (0..chars.len()).rev() {
        let c = chars[at];
        if c.is_ascii_digit() {
            digits += 1;
            continue;
        }
        if decimal.is_some() || thousands.is_some() {
            if Some(c) == decimal {
                if thousands_found || decimal_found {
                    return None;
                }
                decimal_found = true;
            } else if Some(c) == thousands {
                if digits != 3 {
                    return None;
                }
                thousands_found = true;
            }
        } else if let Some(first) = ambiguous {
            if c == first {
                thousands = Some(first);
                thousands_found = true;
                decimal = Some(other(c));
            } else {
                decimal = Some(first);
                decimal_found = true;
                thousands = Some(c);
                thousands_found = true;
            }
        } else if (at == 1 && chars[0] == '0') || digits != 3 {
            decimal = Some(c);
            decimal_found = true;
            thousands = Some(other(c));
        } else {
            ambiguous = Some(c);
        }
        digits = 0;
    }
    let (decimal, thousands) = match (decimal, thousands) {
        (None, None) => ('.', ','),
        (d, t) => (d.unwrap_or('.'), t.unwrap_or(',')),
    };
    let kept: String = mantissa.chars().filter(|c| *c != thousands).collect();
    Some(kept.replace(decimal, "."))
}

fn other(separator: char) -> char {
    if separator == '.' { ',' } else { '.' }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inferred(reference: &str, value: &str) -> Fields {
        let mut fields = Fields {
            reference: reference.into(),
            value: value.into(),
            enabled: true,
            ..Fields::default()
        };
        infer(&mut fields, &["1".into(), "2".into()]);
        fields
    }

    #[test]
    fn passives_read_their_values() {
        let r = inferred("R1", "4k7");
        assert_eq!(
            (&*r.device, &*r.kind, &*r.params, &*r.pins),
            ("R", "", "r=\"4.7k\"", "1=+ 2=-")
        );
        assert_eq!(inferred("C3", "100nF").params, "c=\"100n\"");
        assert_eq!(inferred("C3", "3,300u").params, "c=\"3300u\"");
        assert_eq!(inferred("R2", "1Meg").params, "r=\"1M\"");
        assert_eq!(inferred("L1", "10µH").params, "l=\"10u\"");
        assert_eq!(inferred("R9", "10ohm").params, "r=\"10\"");
        assert_eq!(inferred("R9", "10 Ohm").kind, "=");
        assert_eq!(inferred("R9", "10 Ohm 5%").params, "r=\"10 Ohm\"");
        assert_eq!(inferred("R1", "4k7 5%").params, "r=\"4.7k\"");
        assert_eq!(inferred("C1", "10 uF/50V").params, "c=\"10u\"");
    }

    #[test]
    fn expressions_become_behavioural() {
        let r = inferred("R5", "{rval}");
        assert_eq!((&*r.kind, &*r.params), ("=", "r=\"{rval}\""));
    }

    #[test]
    fn sources_read_dc_and_ac() {
        let v = inferred("V1", "5V");
        assert_eq!((&*v.device, &*v.kind, &*v.params), ("V", "DC", "dc=\"5\" "));
        assert_eq!(inferred("V2", "AC 1").params, "ac=\"1\" ");
        assert_eq!(inferred("I1", "sin(0 1 1k)").params, "dc=\"sin(0 1 1k)\" ");
    }

    #[test]
    fn other_parts_are_left_alone() {
        assert!(!inferred("U1", "LM358").inferred);
        assert!(!inferred("R1", "").inferred);
        let mut three = Fields {
            reference: "R1".into(),
            value: "1k".into(),
            ..Fields::default()
        };
        infer(&mut three, &["1".into(), "2".into(), "3".into()]);
        assert!(!three.inferred);
    }
}
