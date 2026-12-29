//! What a tool was given and what it answered, as it can be read once its step is opened.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So many letters of each are kept. The rest is rarely read, and the conversation is written to disk with each step.
const MOST: usize = 4_000;

/// One use of a tool in full.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Exchange {
    /// The name of the tool, which its icon goes by.
    pub tool: SharedString,
    pub given: SharedString,
    pub answered: SharedString,
}

impl Exchange {
    pub(super) fn of(tool: &'static str, given: &Value) -> Self {
        Self {
            tool: tool.into(),
            given: shortened(&laid_out(given)),
            answered: SharedString::default(),
        }
    }

    /// Notes what came back, be it an answer or the reason why there is none.
    pub(in crate::assistant) fn answer(&mut self, words: &str) {
        self.answered = shortened(words.trim());
    }

    /// Whether there is anything to read in it.
    pub(in crate::assistant) fn is_empty(&self) -> bool {
        self.given.is_empty() && self.answered.is_empty()
    }
}

fn shortened(text: &str) -> SharedString {
    match text.char_indices().nth(MOST) {
        None => text.to_owned().into(),
        Some((end, _)) => {
            let rest = text[end..].chars().count();
            format!("{}…\n{rest} more characters aren't shown.", &text[..end]).into()
        }
    }
}

/// What a tool was given, a line for each value and without the marks of JSON.
fn laid_out(given: &Value) -> String {
    let mut lines = vec![];
    match given {
        Value::Object(_) | Value::Array(_) => lay_out(given, 0, &mut lines),
        Value::Null => {}
        single => lines.push(in_a_line(single).unwrap_or_default()),
    }
    lines.join("\n")
}

fn lay_out(value: &Value, depth: usize, lines: &mut Vec<String>) {
    let margin = "  ".repeat(depth);
    let mut line = |name: String, value: &Value| match in_a_line(value) {
        Some(words) => lines.push(format!("{margin}{name}{words}").trim_end().to_owned()),
        None => {
            lines.push(format!("{margin}{name}").trim_end().to_owned());
            lay_out(value, depth + 1, lines);
        }
    };
    match value {
        Value::Object(fields) => fields
            .iter()
            .for_each(|(name, value)| line(format!("{}: ", name.replace('_', " ")), value)),
        Value::Array(all) => all.iter().for_each(|value| line("- ".to_owned(), value)),
        _ => {}
    }
}

/// A value that needs no lines of its own: a single one, a list of those, or something with a few of them.
fn in_a_line(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("none".to_owned()),
        Value::Bool(is) => Some(if *is { "yes" } else { "no" }.to_owned()),
        Value::Number(number) => Some(number.to_string()),
        Value::String(words) => Some(words.clone()),
        Value::Array(all) if all.iter().any(Value::is_object) => None,
        Value::Array(all) => {
            // A list of points keeps its points apart.
            let one = |value: &Value| match value {
                Value::Array(_) => in_a_line(value).map(|words| format!("({words})")),
                single => in_a_line(single),
            };
            Some(all.iter().map(one).collect::<Option<Vec<_>>>()?.join(", "))
        }
        Value::Object(fields) => {
            let field = |(name, value): (&String, &Value)| match value {
                Value::Array(_) | Value::Object(_) => None,
                _ => Some(format!("{} {}", name.replace('_', " "), in_a_line(value)?)),
            };
            Some(fields.iter().map(field).collect::<Option<Vec<_>>>()?.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_was_given_reads_as_a_list() {
        let given = json!({
            "circuit": "Supply",
            "parts": [
                { "name": "U1", "value": "TPS54202" },
                { "name": "C1", "pins": ["1", "2"] },
            ],
            "size_mm": [50, 30.5],
            "through": [[1, 2], [3, 4]],
            "whole": true,
        });
        let lines = [
            "circuit: Supply",
            "parts:",
            "  - name U1, value TPS54202",
            "  -",
            "    name: C1",
            "    pins: 1, 2",
            "size mm: 50, 30.5",
            "through: (1, 2), (3, 4)",
            "whole: yes",
        ];
        assert_eq!(laid_out(&given), lines.join("\n"));
        assert_eq!(laid_out(&json!({})), "");
        assert_eq!(laid_out(&Value::Null), "");
    }

    #[test]
    fn a_long_one_says_how_much_is_left_out() {
        let mut exchange = Exchange::default();
        assert!(exchange.is_empty());
        exchange.answer(&"Ω".repeat(MOST));
        assert_eq!(exchange.answered.chars().count(), MOST);
        exchange.answer(&"Ω".repeat(MOST + 12));
        assert!(exchange.answered.ends_with("Ω…\n12 more characters aren't shown."));
        assert!(!exchange.is_empty());
    }
}
