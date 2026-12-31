//! Lines without their comments, keywords and numbers, as IBIS writes them.

/// One line of a file, without its comment and without spaces at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line<'a> {
    pub number: usize,
    pub text: &'a str,
}

/// Every line of a file. The comment character starts as `|` and changes with [Comment Char].
pub(super) fn lines(text: &str) -> Vec<Line<'_>> {
    let mut comment = '|';
    let mut out = vec![];
    for (number, raw) in text.lines().enumerate() {
        if let Some((name, rest)) = keyword(raw)
            && name == "comment_char"
        {
            // Such as "|_char", which begins with the old comment character.
            comment = rest.trim().chars().next().unwrap_or(comment);
            continue;
        }
        let text = raw.split(comment).next().unwrap_or("").trim_end();
        out.push(Line {
            number: number + 1,
            text,
        });
    }
    out
}

/// A keyword at the start of a line, in lower case with underscores for spaces, and what follows it on the line.
pub(super) fn keyword(text: &str) -> Option<(String, &str)> {
    let rest = text.strip_prefix('[')?;
    let end = rest.find(']')?;
    let name = rest[..end].trim().to_ascii_lowercase().replace(' ', "_");
    Some((name, &rest[end + 1..]))
}

/// A number as IBIS writes it, such as 2.5, 1.2e-9, 3.3V, 2.1nH or 15p. `NaN` for NA. `None` if it is none.
pub(super) fn number(word: &str) -> Option<f64> {
    if word.eq_ignore_ascii_case("NA") {
        return Some(f64::NAN);
    }
    let end = number_end(word);
    let value: f64 = word.get(..end)?.parse().ok()?;
    // What follows a scale is a unit, such as the V of 3.3V, and says nothing.
    let scale = match word[end..].chars().next() {
        Some('T') => 1e12,
        Some('G') => 1e9,
        Some('M') => 1e6,
        Some('k') => 1e3,
        Some('m') => 1e-3,
        Some('u') => 1e-6,
        Some('n') => 1e-9,
        Some('p') => 1e-12,
        Some('f') => 1e-15,
        _ => 1.0,
    };
    value.is_finite().then_some(value * scale)
}

/// The words of a line, apart where there are spaces or tabs.
pub(super) fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// A subparameter written as `name = value`. The name is compared without case.
pub(super) fn assigned<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (left, right) = text.split_once('=')?;
    left.trim().eq_ignore_ascii_case(name).then(|| right.trim())
}

/// How far the part of a word goes that reads as a number.
fn number_end(word: &str) -> usize {
    let bytes = word.as_bytes();
    let mut at = 0;
    let digits = |at: &mut usize| {
        while *at < bytes.len() && bytes[*at].is_ascii_digit() {
            *at += 1;
        }
    };
    if at < bytes.len() && matches!(bytes[at], b'+' | b'-') {
        at += 1;
    }
    digits(&mut at);
    if at < bytes.len() && bytes[at] == b'.' {
        at += 1;
        digits(&mut at);
    }
    // An exponent only counts with a digit after it, so that 5e is not read as one.
    if at < bytes.len() && matches!(bytes[at], b'e' | b'E') {
        let mut after = at + 1;
        if after < bytes.len() && matches!(bytes[after], b'+' | b'-') {
            after += 1;
        }
        if after < bytes.len() && bytes[after].is_ascii_digit() {
            at = after;
            digits(&mut at);
        }
    }
    at
}
