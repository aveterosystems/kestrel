//! Sums in texts: `@{2 * 3}` is shown as 6.
//!
//! `mod` holds what a sum gives and finds the sums in a text, `parse` reads one and works it out on the
//! way, `numbers` reads and writes numbers such as `4k7` and `10mil`, and `functions` holds what can be
//! called by name.
//!
//! Ported from KiCad's `common/text_eval` and `include/text_eval`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod functions;
mod numbers;
mod parse;
#[cfg(test)]
mod tests;

/// What a sum or a part of one gives.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    Text(String),
}

impl Value {
    /// A text that says a number counts as one.
    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(text) => text.parse().ok(),
        }
    }

    fn text(self) -> String {
        match self {
            Self::Number(number) => numbers::shown(number),
            Self::Text(text) => text,
        }
    }
}

/// The text with every sum worked out. One that makes no sense, or that asks for a variable nobody knows,
/// stays as it is written.
pub fn evaluate(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("@{") {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = crate::variables::closing(rest) else {
            // An open brace belongs to nothing, but another sum may follow it.
            out.push_str("@{");
            rest = &rest[2..];
            continue;
        };
        match parse::worked_out(&rest[2..end]) {
            Some(value) => out.push_str(&value.text()),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}
