//! Numbers, strings and layout as KiCad writes them.
//!
//! `prettify` is ported from KiCad's `common/io/kicad/kicad_io_utils.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{MM, Nm};

/// KiCad keeps lengths in 32 bits, a little short of the full range.
const LIMIT: Nm = i32::MAX as Nm - 10;

/// Millimetres as text, as nanometres. Exact for up to six decimals.
pub(crate) fn parse_length(raw: &[u8]) -> Option<Nm> {
    let (negative, digits) = match raw {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, raw),
    };
    // Up to 11 characters with the point cannot overflow, and nearly every length is that short.
    if !digits.is_empty() && digits.len() <= 11 {
        let (mut value, mut scale, mut seen, mut point) = (0i64, MM, false, false);
        let plain = digits.iter().all(|&b| {
            match b {
                b'0'..=b'9' if !point || scale > 1 => {
                    value = value * 10 + (b - b'0') as i64;
                    seen = true;
                    if point {
                        scale /= 10;
                    }
                }
                b'.' if !point => point = true,
                _ => return false,
            }
            true
        });
        if plain && seen {
            let nm = value.saturating_mul(scale).min(LIMIT);
            return Some(if negative { -nm } else { nm });
        }
    }
    parse_number(raw).map(clamp_mm)
}

/// The nearest length KiCad can hold.
pub(crate) fn clamp_mm(v: f64) -> Nm {
    ((v * MM as f64).round() as Nm).clamp(-LIMIT, LIMIT)
}

pub(crate) fn parse_number(raw: &[u8]) -> Option<f64> {
    let v: f64 = std::str::from_utf8(raw).ok()?.parse().ok()?;
    v.is_finite().then_some(v)
}

/// A length for a file: millimetres with no needless digits.
pub fn length(nm: Nm) -> String {
    let (whole, part) = (nm.unsigned_abs() / MM as u64, nm.unsigned_abs() % MM as u64);
    let sign = if nm < 0 { "-" } else { "" };
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let part = format!("{part:06}");
    format!("{sign}{whole}.{}", part.trim_end_matches('0'))
}

/// Any other number for a file, such as an angle: ten digits at most and no exponent.
pub fn number(v: f64) -> String {
    let rounded: f64 = format!("{v:.9e}").parse().unwrap_or(v);
    // Adding zero turns minus zero into zero.
    (rounded + 0.0).to_string()
}

/// A string for a file, in quotes.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Lays a list out over lines, for a place that is already `depth` lists deep.
pub(crate) fn prettify(source: &str, depth: usize) -> String {
    const XY_COLUMN: usize = 99;
    const WRAP_COLUMN: usize = 72;
    let bytes = source.as_bytes();
    let space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
    let mut out = Vec::with_capacity(source.len() * 2);
    let (mut level, mut column) = (depth, depth);
    let (mut last, mut slashes) = (0u8, 0);
    let (mut quoted, mut spaced, mut wrapped, mut in_xy) = (false, false, false, false);
    let line = |out: &mut Vec<u8>, level: usize| {
        out.push(b'\n');
        out.resize(out.len() + level, b'\t');
    };
    for (i, &b) in bytes.iter().enumerate() {
        if space(b) && !quoted {
            let next = bytes[i..].iter().copied().find(|&b| !space(b)).unwrap_or(0);
            if !spaced && level > depth && last != b'(' && next != b')' && next != b'(' {
                if in_xy || column < WRAP_COLUMN {
                    out.push(b' ');
                    column += 1;
                } else {
                    line(&mut out, level);
                    column = level;
                    wrapped = true;
                }
                spaced = true;
            }
            continue;
        }
        spaced = false;
        if b == b'(' && !quoted {
            let is_xy = bytes[i..].starts_with(b"(xy ");
            if out.is_empty() {
                out.push(b'(');
                column += 1;
            } else if in_xy && is_xy && column < XY_COLUMN {
                out.extend_from_slice(b" (");
                column += 2;
            } else {
                line(&mut out, level);
                out.push(b'(');
                column = level + 1;
            }
            in_xy = is_xy;
            level += 1;
        } else if b == b')' && !quoted {
            level = level.saturating_sub(1);
            if last == b')' || wrapped {
                line(&mut out, level);
                column = level;
                wrapped = false;
            }
            out.push(b')');
            column += 1;
        } else {
            if b == b'\\' {
                slashes += 1;
            } else if b == b'"' && slashes % 2 == 0 {
                quoted = !quoted;
            }
            if b != b'\\' {
                slashes = 0;
            }
            out.push(b);
            column += 1;
        }
        last = b;
    }
    String::from_utf8(out).unwrap_or_else(|_| source.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_exact_both_ways() {
        for (text, nm) in [
            ("0", 0),
            ("-0.000001", -1),
            ("123.456789", 123_456_789),
            ("-7", -7_000_000),
            (".5", 500_000),
            ("0.1234565", 123_457),
            ("1e-3", 1000),
            ("9999999", LIMIT),
            ("-99999999999999", -LIMIT),
        ] {
            assert_eq!(parse_length(text.as_bytes()), Some(nm), "{text}");
        }
        for bad in ["", "-", ".", "1.2.3", "nan", "inf", "1mm"] {
            assert_eq!(parse_length(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(length(-1), "-0.000001");
        assert_eq!(length(25_400_000), "25.4");
        assert_eq!(length(-7_000_000), "-7");
    }

    #[test]
    fn numbers_have_ten_digits_and_no_exponent() {
        assert_eq!(number(1.0 / 3.0), "0.3333333333");
        assert_eq!(number(0.00001), "0.00001");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(270.0), "270");
    }

    #[test]
    fn layout_follows_kicad() {
        let zone = "(zone (net 1) (polygon (pts (xy 1 2) (xy 3 4))) (name \"a (b\"))";
        let want = "(zone\n\t\t(net 1)\n\t\t(polygon\n\t\t\t(pts\n\t\t\t\t(xy 1 2) (xy 3 4)\n\t\t\t)\n\t\t)\n\t\t(name \"a (b\")\n\t)";
        assert_eq!(prettify(zone, 1), want);
    }
}
