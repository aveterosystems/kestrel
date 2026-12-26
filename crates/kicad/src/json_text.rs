//! A JSON file changed in place: what is not changed stays as it is written, to the byte.
//!
//! What comes in is laid out as KiCad has it, with the indent of what stands beside it and the names in order.

use std::collections::HashMap;
use std::ops::Range;

use serde_json::Value;
use serde_json::value::RawValue;

/// How far more is indented what stands inside something.
const INDENT: &str = "  ";

/// One step on the way to a value.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Step<'a> {
    Key(&'a str),
    At(usize),
}

pub(crate) struct JsonText {
    text: String,
}

/// What stands in an object or a list, each with where its value is. Those of a list have no names.
struct Inside {
    entries: Vec<(String, Range<usize>)>,
    is_list: bool,
}

impl JsonText {
    /// Fails when it isn't JSON.
    pub fn new(text: String) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<&RawValue>(&text)?;
        Ok(Self { text })
    }

    pub fn is_object(&self) -> bool {
        self.text.trim_start().starts_with('{')
    }

    pub fn as_text(&self) -> &str {
        &self.text
    }

    pub fn into_text(self) -> String {
        self.text
    }

    /// Gives the value at a place another value. What is not there yet comes in, with all it stands in, but only
    /// objects can be made on the way.
    pub fn set(&mut self, path: &[Step], value: &Value) {
        let mut place = self.whole();
        for (n, step) in path.iter().enumerate() {
            let Some(inside) = self.inside(&place).filter(|inside| inside.takes(*step)) else {
                let (indent, value) = (self.indent_at(place.start), nested(&path[n..], value));
                return self.text.replace_range(place, &laid_out(&value, &indent));
            };
            match inside.find(*step) {
                Some(found) => place = found,
                None => return self.insert(&place, &inside, *step, &nested(&path[n + 1..], value)),
            }
        }
        let text = laid_out(value, &self.indent_at(place.start));
        self.text.replace_range(place, &text);
    }

    /// Puts a value into a list before the one that has this place now, or at its end. A list that isn't there is made.
    pub fn insert_at(&mut self, path: &[Step], at: usize, value: &Value) {
        let list = self.find(path);
        match list.and_then(|place| Some((self.inside(&place).filter(|inside| inside.is_list)?, place))) {
            Some((inside, place)) => self.insert(&place, &inside, Step::At(at), value),
            None => self.set(path, &Value::Array(vec![value.clone()])),
        }
    }

    /// Takes a value away with its name. Nothing happens when it isn't there.
    pub fn remove(&mut self, path: &[Step]) {
        let Some((last, before)) = path.split_last() else {
            return;
        };
        let Some(place) = self.find(before) else { return };
        let Some(inside) = self.inside(&place) else { return };
        let Some(n) = inside.position(*last) else { return };
        let value = &inside.entries[n].1;
        let gone = match (n.checked_sub(1), inside.entries.get(n + 1)) {
            (Some(previous), _) => inside.entries[previous].1.end..value.end,
            (None, Some(next)) => self.start_of(&inside, 0, &place)..self.start_after(value.end, next.1.start),
            (None, None) => place.start + 1..place.end - 1,
        };
        self.text.replace_range(gone, "");
    }

    /// Where the value at a place stands in the text.
    fn find(&self, path: &[Step]) -> Option<Range<usize>> {
        path.iter()
            .try_fold(self.whole(), |place, step| self.inside(&place)?.find(*step))
    }

    fn whole(&self) -> Range<usize> {
        let start = self.text.len() - self.text.trim_start().len();
        start..self.text.trim_end().len()
    }

    /// `None` for a value that holds no others.
    fn inside(&self, place: &Range<usize>) -> Option<Inside> {
        let text = &self.text[place.clone()];
        let whereabouts = |raw: &RawValue| {
            let start = raw.get().as_ptr() as usize - self.text.as_ptr() as usize;
            start..start + raw.get().len()
        };
        let is_list = text.starts_with('[');
        let entries = if is_list {
            let list: Vec<&RawValue> = serde_json::from_str(text).ok()?;
            list.into_iter().map(|raw| (String::new(), whereabouts(raw))).collect()
        } else if text.starts_with('{') {
            let all: HashMap<String, &RawValue> = serde_json::from_str(text).ok()?;
            let mut all: Vec<_> = all.into_iter().map(|(name, raw)| (name, whereabouts(raw))).collect();
            all.sort_by_key(|entry| entry.1.start);
            all
        } else {
            return None;
        };
        Some(Inside { entries, is_list })
    }

    fn insert(&mut self, place: &Range<usize>, inside: &Inside, step: Step, value: &Value) {
        let at = match step {
            Step::At(at) => at.min(inside.entries.len()),
            Step::Key(key) => {
                let after = inside.entries.iter().position(|entry| *entry.0 > *key);
                after.unwrap_or(inside.entries.len())
            }
        };
        let Some(last) = inside.entries.last() else {
            let around = self.indent_at(place.start);
            let own = format!("{around}{INDENT}");
            let text = named(step, &laid_out(value, &own));
            let ends = if inside.is_list { ['[', ']'] } else { ['{', '}'] };
            let text = format!("{}\n{own}{text}\n{around}{}", ends[0], ends[1]);
            return self.text.replace_range(place.clone(), &text);
        };
        // Whatever stands before the first one stands before each.
        let first = self.start_of(inside, 0, place);
        let gap = self.text[place.start + 1..first].to_owned();
        let indent = gap.rsplit_once('\n').map_or("", |(_, indent)| indent);
        let text = named(step, &laid_out(value, indent));
        if at == inside.entries.len() {
            self.text.insert_str(last.1.end, &format!(",{gap}{text}"));
        } else {
            let start = self.start_of(inside, at, place);
            self.text.insert_str(start, &format!("{text},{gap}"));
        }
    }

    /// Where an entry starts, with its name.
    fn start_of(&self, inside: &Inside, n: usize, place: &Range<usize>) -> usize {
        let value = inside.entries[n].1.start;
        match n.checked_sub(1) {
            Some(previous) => self.start_after(inside.entries[previous].1.end, value),
            None => self.start_after(place.start, value),
        }
    }

    /// Where the next entry starts after the comma or bracket at `from`. Its value is at `value`.
    fn start_after(&self, from: usize, value: usize) -> usize {
        let is_gap = |c: char| c.is_ascii_whitespace() || matches!(c, ',' | '{' | '[');
        // A list in a list starts with a bracket of its own, so it is never looked for past the value.
        let gap = self.text[from..value].find(|c: char| !is_gap(c));
        gap.map_or(value, |gap| from + gap)
    }

    /// The white space that the line with this place starts with.
    fn indent_at(&self, at: usize) -> String {
        let line = self.text[..at].rfind('\n').map_or(0, |n| n + 1);
        let is_space = |c: &char| matches!(c, ' ' | '\t');
        self.text[line..].chars().take_while(is_space).collect()
    }
}

impl Inside {
    fn takes(&self, step: Step) -> bool {
        matches!(step, Step::At(_)) == self.is_list
    }

    fn position(&self, step: Step) -> Option<usize> {
        match step {
            Step::At(at) => (self.is_list && at < self.entries.len()).then_some(at),
            Step::Key(key) => self.entries.iter().position(|entry| !self.is_list && entry.0 == key),
        }
    }

    fn find(&self, step: Step) -> Option<Range<usize>> {
        Some(self.entries[self.position(step)?].1.clone())
    }
}

/// A value inside new objects with the names of what is left of its path.
fn nested(path: &[Step], value: &Value) -> Value {
    path.iter().rev().fold(value.clone(), |value, step| match step {
        Step::Key(key) => Value::Object([((*key).to_owned(), value)].into_iter().collect()),
        Step::At(_) => Value::Array(vec![value]),
    })
}

fn named(step: Step, value: &str) -> String {
    match step {
        Step::Key(key) => format!("{}: {value}", Value::from(key)),
        Step::At(_) => value.to_owned(),
    }
}

/// The text of a value whose first line is already indented.
fn laid_out(value: &Value, indent: &str) -> String {
    // No new line can be in a name or a word, as JSON writes them another way.
    format!("{value:#}").replace('\n', &format!("\n{indent}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Step::{At, Key};
    use super::*;

    const FILE: &str = "{\n  \"b\": {\n    \"list\": [\n      {\n        \"x\": 1.50\n      },\n      2\n    ],\n    \"none\": {}\n  },\n  \"d\" :  \"ü\\u00fc\"\n}\n";

    fn changed(change: impl FnOnce(&mut JsonText)) -> String {
        let mut text = JsonText::new(FILE.to_owned()).unwrap();
        change(&mut text);
        serde_json::from_str::<Value>(&text.text).unwrap();
        text.into_text()
    }

    #[test]
    fn only_what_is_changed_is_written_anew() {
        let set = changed(|t| t.set(&[Key("b"), Key("list"), At(0), Key("x")], &json!(2.0)));
        assert_eq!(set, FILE.replace("1.50", "2.0"));
        let new = changed(|t| t.set(&[Key("b"), Key("list"), At(0), Key("a")], &json!("w")));
        assert_eq!(new, FILE.replace("\"x\"", "\"a\": \"w\",\n        \"x\""));
        let last = changed(|t| t.set(&[Key("b"), Key("list"), At(0), Key("y")], &json!([])));
        assert_eq!(last, FILE.replace("1.50", "1.50,\n        \"y\": []"));
        let whole = changed(|t| t.set(&[Key("c"), Key("in")], &json!([1])));
        let made = "\"c\": {\n    \"in\": [\n      1\n    ]\n  },\n  \"d\"";
        assert_eq!(whole, FILE.replace("\"d\"", made));
        // Something that holds nothing gives way.
        let over = changed(|t| t.set(&[Key("d"), Key("in")], &json!(1)));
        assert_eq!(over, FILE.replace("\"ü\\u00fc\"", "{\n    \"in\": 1\n  }"));
        let first = changed(|t| t.set(&[Key("b"), Key("none"), Key("in")], &json!(1)));
        assert_eq!(first, FILE.replace("{}", "{\n      \"in\": 1\n    }"));
    }

    #[test]
    fn lists_grow_and_what_goes_leaves_no_gap() {
        let list = [Key("b"), Key("list")];
        let front = changed(|t| t.insert_at(&list, 0, &json!(0)));
        assert_eq!(front, FILE.replace("[\n", "[\n      0,\n"));
        let end = changed(|t| t.insert_at(&list, 9, &json!({"k": 1})));
        assert_eq!(
            end,
            FILE.replace("      2\n", "      2,\n      {\n        \"k\": 1\n      }\n")
        );
        let made = changed(|t| t.insert_at(&[Key("a")], 0, &json!(1)));
        assert_eq!(made, FILE.replacen("\"b\"", "\"a\": [\n    1\n  ],\n  \"b\"", 1));

        assert_eq!(
            changed(|t| t.remove(&[Key("b"), Key("list"), At(1)])),
            FILE.replace(",\n      2", "")
        );
        assert_eq!(
            changed(|t| t.remove(&[Key("b"), Key("list"), At(0)])),
            FILE.replace("{\n        \"x\": 1.50\n      },\n      ", "")
        );
        let only = changed(|t| t.remove(&[Key("b"), Key("list"), At(0), Key("x")]));
        assert_eq!(only, FILE.replace("{\n        \"x\": 1.50\n      }", "{}"));
        assert_eq!(changed(|t| t.remove(&[Key("b"), Key("no"), At(0)])), FILE);
    }
}
