//! Numbers as people write them on a schematic: `4k7`, `3.3M`, `10mil`, `1e-3`.

/// How many millimetres each unit of length has. Angles and times are taken as they are.
const UNITS: [(&str, f64); 10] = [
    ("thou", 0.0254),
    ("deg", 1.0),
    ("mm", 1.0),
    ("cm", 10.0),
    ("in", 25.4),
    ("mil", 0.0254),
    ("um", 0.001),
    ("ps", 1.0),
    ("fs", 1.0),
    ("\"", 25.4),
];

const PREFIXES: [(char, f64); 17] = [
    ('a', 1e-18),
    ('f', 1e-15),
    ('p', 1e-12),
    ('n', 1e-9),
    ('u', 1e-6),
    ('µ', 1e-6),
    ('μ', 1e-6),
    ('m', 1e-3),
    ('R', 1.0),
    ('F', 1.0),
    ('k', 1e3),
    ('K', 1e3),
    ('M', 1e6),
    ('G', 1e9),
    ('T', 1e12),
    ('P', 1e15),
    ('E', 1e18),
];

/// The number at the start of a text that starts with one, and what follows it.
pub(super) fn read(text: &str) -> Option<(f64, &str)> {
    let (whole, mut rest) = split_digits(text);
    let (mut digits, mut scale) = (whole.to_owned(), None);
    if let Some(after) = rest.strip_prefix('.') {
        digits.push('.');
        rest = after;
    } else if exponent(rest).is_none()
        && let Some((prefix, after)) = prefix(rest)
    {
        // In `4k7` the letter stands where the point would.
        digits.push('.');
        (scale, rest) = (Some(prefix), after);
    }
    let (fraction, after) = split_digits(rest);
    digits.push_str(fraction);
    rest = after;
    if let Some((exponent, after)) = exponent(rest) {
        digits.push_str(exponent);
        rest = after;
    }
    if scale.is_none()
        && let Some((prefix, after)) = prefix(rest)
    {
        (scale, rest) = (Some(prefix), after);
    }
    let value = digits.parse::<f64>().ok()? * scale.unwrap_or(1.0);
    let unit = word(rest.trim_start());
    let known = UNITS.iter().find(|(name, _)| *name == unit);
    let (value, rest) = match known {
        Some((_, millimetres)) => (value * millimetres, &rest.trim_start()[unit.len()..]),
        None => (value, rest),
    };
    value.is_finite().then_some((value, rest))
}

fn split_digits(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len()))
}

fn exponent(text: &str) -> Option<(&str, &str)> {
    let after = text.strip_prefix(['e', 'E'])?;
    let (number, rest) = split_digits(after.strip_prefix(['+', '-']).unwrap_or(after));
    (!number.is_empty()).then(|| (&text[..text.len() - rest.len()], rest))
}

/// How much a letter such as `k` makes of a number, unless it starts a unit.
fn prefix(text: &str) -> Option<(f64, &str)> {
    let word = word(text);
    if UNITS.iter().any(|(name, _)| *name == word) {
        return None;
    }
    let first = text.chars().next()?;
    let (_, scale) = PREFIXES.iter().find(|(letter, _)| *letter == first)?;
    let rest = &text[first.len_utf8()..];
    // These two only mark the place of the point.
    let is_word = rest.starts_with(|c: char| c.is_alphabetic() || c == '_');
    (!(is_word && matches!(first, 'R' | 'F'))).then_some((*scale, rest))
}

/// The letters and quotes a text starts with.
fn word(text: &str) -> &str {
    let is_letter = |c: char| c.is_alphabetic() || matches!(c, '"' | '\'');
    &text[..text.find(|c| !is_letter(c)).unwrap_or(text.len())]
}

/// A number with as many digits as it needs. One that is whole but for rounding is shown as whole.
pub(super) fn shown(number: f64) -> String {
    let whole = number.round();
    if (number - whole).abs() < 1e-10 && whole.abs() < 1e15 {
        return format!("{whole}");
    }
    if number.is_finite() && !(1e-4..1e16).contains(&number.abs()) {
        let text = format!("{number:e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        let (sign, power) = power.strip_prefix('-').map_or(('+', power), |power| ('-', power));
        return format!("{digits}e{sign}{power:0>2}");
    }
    format!("{number}")
}
