//! Numbers as KiCad's `Sim.*` fields write them, and as SPICE reads them.
//!
//! Ported from KiCad: eeschema/sim/sim_value.cpp, sim_value.h.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! The fields use SI prefixes, where `M` is mega. SPICE ignores case, so it reads `M` as milli and
//! needs `Meg`. A value that is not a number, such as an expression, is passed on as it is.

/// A value in SI notation as SPICE has to read it: `1M` becomes `1Meg`, `1.5e3` becomes `1.5k`.
pub fn to_spice(text: &str) -> String {
    convert(text, Notation::Si, Notation::Spice).unwrap_or_else(|| text.replace(',', "."))
}

/// A value in SPICE notation as the fields write it: `100meg` becomes `100M`, `1e10` becomes
/// `10G`. One that is not a number stays as written.
pub(crate) fn from_spice(text: &str) -> String {
    convert(text, Notation::Spice, Notation::Si).unwrap_or_else(|| text.to_owned())
}

/// As KiCad's SIM_VALUE::ConvertNotation. `None` when the text is no number in the first notation.
fn convert(text: &str, from: Notation, to: Notation) -> Option<String> {
    if text.chars().all(|c| c == '.' || c.is_ascii_digit()) {
        return Some(text.to_owned());
    }
    let text = text.replace(',', ".");
    let number = parse(&text, from)?;
    let exponent = number.exponent + number.prefix;
    let (prefix, reduction) = prefix_of(exponent as f64, to);
    let shown = number.significand * 10f64.powi(exponent - reduction);
    Some(format!("{}{prefix}", general(shown)))
}

/// Whether a text is a number in SI notation, as `1k`, `4.7u` or `2e3`.
pub(crate) fn is_si_number(text: &str) -> bool {
    parse(text, Notation::Si).is_some()
}

/// The number a value typed by a person stands for, as KiCad's simulation settings read it: `m` is
/// milli, `M` and `Meg` are mega, and letters after the prefix are units, as in `10uF`. `4k7` is no
/// number.
pub fn number(text: &str) -> Option<f64> {
    let found = parse(text.trim(), Notation::Typed)?;
    // Through text, so that `10u` is exactly the double nearest 1e-5.
    format!("{}e{}", found.digits, found.exponent + found.prefix)
        .parse()
        .ok()
}

/// Writes a number shortly, with an SI prefix as SPICE reads it: `0.001` is `1m`, `2e6` is `2Meg`.
pub fn spice_number(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return general(value);
    }
    let exponent = value.abs().log10().floor();
    let (prefix, reduction) = prefix_of(exponent, Notation::Spice);
    format!("{}{prefix}", general(value / 10f64.powi(reduction)))
}

#[derive(Clone, Copy, PartialEq)]
enum Notation {
    Si,
    Spice,
    /// As in KiCad's eeschema/sim/spice_value.cpp: SPICE, but `M` is mega.
    Typed,
}

struct Parsed<'a> {
    digits: &'a str,
    significand: f64,
    exponent: i32,
    prefix: i32,
}

/// Reads `significand [e exponent] [prefix]`, and in SPICE notation any letters after it.
fn parse(text: &str, notation: Notation) -> Option<Parsed<'_>> {
    let bytes = text.as_bytes();
    let mut at = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        at += 1;
    }
    let digits_start = at;
    while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.') {
        at += 1;
    }
    let digits_end = at;
    let significand: f64 = text[..at].parse().ok().filter(|_| at > digits_start)?;
    let mut exponent = 0;
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let start = at + 1;
        let mut end = start;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if let Ok(power) = text[start..end].parse() {
            exponent = power;
            at = end;
        }
    }
    let (prefix, length) = prefix_at(&text[at..], notation)?;
    let rest = &text[at + length..];
    let is_done = match notation {
        Notation::Si => rest.is_empty(),
        Notation::Spice | Notation::Typed => rest.chars().all(|c| c.is_ascii_alphabetic()),
    };
    is_done.then_some(Parsed {
        digits: &text[..digits_end],
        significand,
        exponent,
        prefix,
    })
}

/// The power of ten of the prefix at the start, and its length. `None` when it cannot be read.
fn prefix_at(text: &str, notation: Notation) -> Option<(i32, usize)> {
    if notation != Notation::Si {
        if text.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("meg")) {
            return Some((6, 3));
        }
        let first = text.chars().next();
        if notation == Notation::Typed && first == Some('M') {
            return Some((6, 1));
        }
        let power = match first.map(|c| c.to_ascii_lowercase()) {
            Some('f') => -15,
            Some('p') => -12,
            Some('n') => -9,
            Some('u') => -6,
            Some('m') => -3,
            Some('k') => 3,
            Some('g') => 9,
            Some('t') => 12,
            _ => return Some((0, 0)),
        };
        return Some((power, 1));
    }
    let power = match text.chars().next() {
        None => return Some((0, 0)),
        Some('a') => -18,
        Some('f') => -15,
        Some('p') => -12,
        Some('n') => -9,
        Some('u') => -6,
        Some('m') => -3,
        Some('k' | 'K') => 3,
        Some('M') => 6,
        Some('G') => 9,
        Some('T') => 12,
        Some('P') => 15,
        Some('E') => 18,
        Some(_) => return None,
    };
    Some((power, 1))
}

/// The prefix for a power of ten, and the power it stands for.
fn prefix_of(exponent: f64, notation: Notation) -> (&'static str, i32) {
    let si = notation == Notation::Si;
    match exponent {
        e if si && (-18.0..=-15.0).contains(&e) => ("a", -18),
        e if (-15.0..-12.0).contains(&e) => ("f", -15),
        e if (-12.0..-9.0).contains(&e) => ("p", -12),
        e if (-9.0..-6.0).contains(&e) => ("n", -9),
        e if (-6.0..-3.0).contains(&e) => ("u", -6),
        e if (-3.0..0.0).contains(&e) => ("m", -3),
        e if (0.0..3.0).contains(&e) => ("", 0),
        e if (3.0..6.0).contains(&e) => ("k", 3),
        e if (6.0..9.0).contains(&e) => (if si { "M" } else { "Meg" }, 6),
        e if (9.0..12.0).contains(&e) => ("G", 9),
        e if (12.0..15.0).contains(&e) => ("T", 12),
        e if si && (15.0..18.0).contains(&e) => ("P", 15),
        e if si && (18.0..=21.0).contains(&e) => ("E", 18),
        _ => ("", 0),
    }
}

/// A number as C's `%g` writes it: six significant digits, no trailing zeros.
pub(crate) fn general(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-5..6).contains(&exponent) {
        let mantissa = format!("{:.5e}", value);
        let (digits, power) = mantissa.split_once('e').unwrap_or((&mantissa, "0"));
        let power: i32 = power.parse().unwrap_or(0);
        let sign = if power < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trim_zeros(digits), power.abs());
    }
    let decimals = (5 - exponent).max(0) as usize;
    trim_zeros(&format!("{value:.decimals$}")).to_owned()
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

/// A figure as a reader takes it, to three figures with an SI prefix: `7.50 V`, `1.59 kHz`,
/// `-2.50 mA`. Decibels and degrees take no prefix: `-72.1 dB`, `0.256 dB`.
pub fn engineering(value: f64, unit: &str) -> String {
    const PREFIXES: [&str; 11] = ["f", "p", "n", "µ", "m", "", "k", "M", "G", "T", "P"];
    if value == 0.0 || !value.is_finite() {
        return format!("{} {unit}", if value == 0.0 { "0".into() } else { value.to_string() });
    }
    if matches!(unit, "dB" | "°") {
        let places = (2 - value.abs().log10().floor() as i32).clamp(0, 6) as usize;
        return format!("{value:.places$} {unit}");
    }
    let thousands = (value.abs().log10() / 3.0).floor().clamp(-5.0, 5.0) as i32;
    let mut scaled = value / 10f64.powi(3 * thousands);
    let mut at = (thousands + 5) as usize;
    // Rounding to three figures can make 999.6 into 1000, which reads better as 1.00 of the next.
    if (scaled.abs() * 100.0).round() / 100.0 >= 999.5 && at + 1 < PREFIXES.len() {
        scaled /= 1000.0;
        at += 1;
    }
    let places = if scaled.abs() >= 99.95 {
        0
    } else if scaled.abs() >= 9.995 {
        1
    } else {
        2
    };
    format!("{scaled:.places$} {}{unit}", PREFIXES[at])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decibels_and_degrees_take_no_prefix() {
        assert_eq!(engineering(-72.1, "dB"), "-72.1 dB");
        assert_eq!(engineering(0.256, "dB"), "0.256 dB");
        assert_eq!(engineering(-180.0, "°"), "-180 °");
        assert_eq!(engineering(1500.0, "dB"), "1500 dB");
    }

    #[test]
    fn mega_becomes_meg_and_plain_numbers_stay() {
        assert_eq!(to_spice("1M"), "1Meg");
        assert_eq!(to_spice("100u"), "100u");
        assert_eq!(to_spice("1.5k"), "1.5k");
        assert_eq!(to_spice("1e3"), "1k");
        assert_eq!(to_spice("2.2"), "2.2");
        assert_eq!(to_spice("1000"), "1000");
        assert_eq!(to_spice("-1"), "-1");
        assert_eq!(to_spice("1/tstop"), "1/tstop");
        assert_eq!(to_spice("4k7"), "4k7");
    }

    #[test]
    fn spice_values_become_si() {
        assert_eq!(from_spice("100meg"), "100M");
        assert_eq!(from_spice("1e10"), "10G");
        assert_eq!(from_spice("1m"), "1m");
        assert_eq!(from_spice("-4"), "-4");
        assert_eq!(from_spice("0.5n"), "0.5n");
        assert_eq!(from_spice("tstop"), "tstop");
    }

    #[test]
    fn numbers_read_in_both_notations() {
        assert_eq!(number("1Meg"), Some(1e6));
        assert_eq!(number("1M"), Some(1e6));
        assert_eq!(number("1m"), Some(1e-3));
        assert_eq!(number("4k7"), None);
        assert_eq!(number("10uF"), Some(10e-6));
        assert_eq!(number("2.5m"), Some(2.5e-3));
        assert_eq!(number("1e-3"), Some(1e-3));
        assert_eq!(number("abc"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn numbers_written_with_prefixes() {
        assert_eq!(spice_number(0.001), "1m");
        assert_eq!(spice_number(2e6), "2Meg");
        assert_eq!(spice_number(1.5e-9), "1.5n");
        assert_eq!(spice_number(0.0), "0");
        assert_eq!(general(5e-7), "5e-07");
        assert_eq!(general(0.00125), "0.00125");
    }

    #[test]
    fn figures_read_with_prefixes() {
        assert_eq!(engineering(7.5, "V"), "7.50 V");
        assert_eq!(engineering(1591.55, "Hz"), "1.59 kHz");
        assert_eq!(engineering(-2.5e-3, "A"), "-2.50 mA");
        assert_eq!(engineering(0.0, "V"), "0 V");
        assert_eq!(engineering(999.96, "Hz"), "1.00 kHz");
        assert_eq!(engineering(123.4e-6, "s"), "123 µs");
        assert_eq!(engineering(45.0, "°"), "45.0 °");
    }
}
