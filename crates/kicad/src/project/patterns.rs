//! The names a net class can be given to: one net, those a pattern matches, or the nets of a bus.

use regex::Regex;

/// Longer buses than this are taken as plain text, so a slip cannot fill the memory.
const LONGEST_BUS: u64 = 4096;

#[derive(Debug)]
pub(super) struct Pattern {
    text: String,
    /// The text as a regular expression and as a wildcard. A net may match either.
    rules: Vec<Regex>,
}

impl Pattern {
    pub fn new(text: String) -> Self {
        let wildcard = regex::escape(&text).replace(r"\*", ".*").replace(r"\?", ".");
        // Text with nothing special in it only matches itself.
        let special = |c: char| ".*+?^${}()|[]/\\".contains(c);
        let rules = match text.contains(special) {
            true => [text.as_str(), wildcard.as_str()]
                .iter()
                .filter_map(|r| Regex::new(&format!("^(?:{r})$")).ok())
                .collect(),
            false => Vec::new(),
        };
        Self { text, rules }
    }

    pub fn matches(&self, net: &str) -> bool {
        self.text == net || self.rules.iter().any(|r| r.is_match(net))
    }
}

/// `D[0..7]` as `D0` to `D7` and `{A B}` as `A` and `B`. Anything else is itself.
pub(super) fn bus_members(pattern: &str, depth: usize, out: &mut Vec<String>) {
    let vector = || {
        let (prefix, rest) = pattern.split_once('[')?;
        let (range, suffix) = rest.split_once(']')?;
        let (a, b) = range.split_once("..")?;
        let (a, b) = (a.parse::<u64>().ok()?, b.parse::<u64>().ok()?);
        let plain = !pattern.contains(' ') && !suffix.contains(['[', ']']) && a.abs_diff(b) < LONGEST_BUS;
        plain.then(|| (a.min(b)..=a.max(b)).map(move |n| format!("{prefix}{n}{suffix}")))
    };
    let group = || {
        let (prefix, members) = pattern.strip_suffix('}')?.split_once('{')?;
        // These mark overbars and raised or lowered text, not a bus.
        (!prefix.ends_with(['~', '^', '_', '$']) && !prefix.contains(' ')).then_some(members)
    };
    if let Some(members) = vector() {
        out.extend(members);
    } else if let Some(members) = group().filter(|_| depth < 8) {
        members.split_whitespace().for_each(|m| bus_members(m, depth + 1, out));
    } else {
        out.push(pattern.to_owned());
    }
}
