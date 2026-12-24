//! Numbers and strings as KiCad writes them.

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
}
