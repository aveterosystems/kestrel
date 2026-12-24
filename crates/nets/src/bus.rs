//! Net names as KiCad writes them, and the names a bus stands for.
//!
//! Ported from KiCad: common/project/net_settings.cpp and common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Copyright (C) 2020 CERN

/// What a bus label stands for.
#[derive(Debug, PartialEq)]
pub(crate) enum Bus {
    /// `D[0..7]`: every member in full.
    Vector(Vec<String>),
    /// `USB{DP DM}`: the prefix, and the members, which can be buses or aliases themselves.
    Group(String, Vec<String>),
}

/// A name as it is kept in a net: `/` only ever splits sheets.
pub fn escape(s: &str) -> String {
    s.replace('/', "{slash}").replace(['\n', '\r'], "")
}

/// A name as it is shown.
pub fn unescape(s: &str) -> String {
    let mut open = vec![];
    // Where the brace opened at each place closes.
    let mut closes = std::collections::HashMap::new();
    for (i, c) in s.bytes().enumerate() {
        match c {
            b'{' => open.push(i),
            b'}' => {
                if let Some(o) = open.pop() {
                    closes.insert(o, i);
                }
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(next) = s[at..].find('{') {
        let open = at + next;
        let before = s[at..open].chars().next_back();
        out.push_str(&s[at..open]);
        let Some(&close) = closes.get(&open) else {
            out.push('{');
            at = open + 1;
            continue;
        };
        let token = &s[open + 1..close];
        let known = match token {
            _ if matches!(before, Some('$' | '~' | '^' | '_')) => None,
            "dblquote" => Some("\""),
            "quote" => Some("'"),
            "lt" => Some("<"),
            "gt" => Some(">"),
            "backslash" => Some("\\"),
            "slash" => Some("/"),
            "bar" => Some("|"),
            "comma" => Some(","),
            "colon" => Some(":"),
            "space" => Some(" "),
            "dollar" => Some("$"),
            "tab" => Some("\t"),
            "return" => Some("\n"),
            "brace" => Some("{"),
            _ => None,
        };
        match known {
            Some(k) => {
                out.push_str(k);
                at = close + 1;
            }
            None => {
                out.push('{');
                at = open + 1;
            }
        }
    }
    out.push_str(&s[at..]);
    out
}

/// Whether an escaped label names a bus.
pub fn is_bus(label: &str) -> bool {
    parse(label).is_some()
}

/// What an escaped label means as a bus, if it is one.
pub(crate) fn parse(label: &str) -> Option<Bus> {
    if !label.contains(['[', '{']) {
        return None;
    }
    let text: Vec<char> = unescape(label).chars().collect();
    vector(&text)
        .map(Bus::Vector)
        .or_else(|| group(&text).map(|(p, m)| Bus::Group(p, m)))
}

fn marks(c: char) -> bool {
    matches!(c, '_' | '^' | '~')
}

/// Reads characters, with quotes and escaped spaces taken in. `None` stands for a character that
/// means something, whose place `at` still points to.
struct Reader<'a> {
    text: &'a [char],
    at: usize,
    quoted: bool,
}

impl Reader<'_> {
    /// Adds plain characters to `out` until one that means something, which it returns.
    fn next(&mut self, out: &mut String) -> Option<char> {
        while let Some(&c) = self.text.get(self.at) {
            let after = self.text.get(self.at + 1).copied();
            let escaped = self.text[..self.at].iter().rev().take_while(|c| **c == '\\').count() % 2 == 1;
            self.at += 1;
            if c == '"' && !escaped {
                self.quoted = !self.quoted;
            } else if c == '\\' && after.is_some_and(|a| self.quoted || a == ' ') {
                out.extend(after);
                self.at += 1;
            } else if self.quoted || !matches!(c, '{' | '}' | '[' | ']' | ' ' | ',') {
                out.push(c);
            } else {
                return Some(c);
            }
        }
        None
    }

    /// Whether the brace just read opens an overbar, a superscript or a subscript.
    fn marked(&self) -> bool {
        self.at >= 2 && marks(self.text[self.at - 2])
    }
}

fn vector(text: &[char]) -> Option<Vec<String>> {
    let mut r = Reader {
        text,
        at: 0,
        quoted: false,
    };
    let mut prefix = String::new();
    let (mut depth, mut wraps_name) = (0, false);
    loop {
        match r.next(&mut prefix)? {
            '{' if r.marked() => {
                depth += 1;
                prefix.push('{');
            }
            '}' => {
                depth -= 1;
                prefix.push('}');
            }
            ',' => prefix.push(','),
            '[' => break,
            _ => return None,
        }
    }
    if depth > 0
        && let Some(open) = prefix.rfind('{')
        && prefix[..open].ends_with(marks)
    {
        // `D_{[1..2]}` marks the numbers and `~{BE[0..3]}` the whole name.
        if open + 1 == prefix.len() {
            prefix.truncate(open - 1);
        } else {
            wraps_name = true;
        }
    }
    let rest: String = text[r.at..].iter().collect();
    let (range, tail) = rest.split_once(']')?;
    let (from, to) = range.split_once("..")?;
    let number = |s: &str| {
        // KiCad reads a missing number as zero.
        let digits = s.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| s.parse::<u32>().unwrap_or(0))
    };
    let (from, to) = (number(from)?, number(to)?);
    let mut suffix = String::new();
    for c in tail.chars() {
        match c {
            '}' => {
                depth -= 1;
                if wraps_name {
                    suffix.push('}');
                }
            }
            '+' | '-' | 'P' | 'N' => suffix.push(c),
            _ => return None,
        }
    }
    let (from, to) = (from.min(to), from.max(to));
    // shortcut: a bus stops at 65536 wires, raise it if a real one is ever wider. A damaged file
    // must not fill the memory.
    if depth != 0 || from == to || to - from >= 1 << 16 {
        return None;
    }
    Some((from..=to).map(|i| format!("{prefix}{i}{suffix}")).collect())
}

fn group(text: &[char]) -> Option<(String, Vec<String>)> {
    let mut r = Reader {
        text,
        at: 0,
        quoted: false,
    };
    let mut prefix = String::new();
    let mut depth = 0;
    loop {
        match r.next(&mut prefix)? {
            '{' if r.marked() => {
                depth += 1;
                prefix.push('{');
            }
            '{' => break,
            '}' => {
                depth -= 1;
                prefix.push('}');
            }
            ',' => prefix.push(','),
            _ => return None,
        }
    }
    if depth != 0 {
        return None;
    }
    let mut members = vec![];
    let mut member = String::new();
    let mut end = |member: &mut String| {
        if !member.is_empty() {
            members.push(escape(&member.replace(' ', "\\ ")));
            member.clear();
        }
    };
    loop {
        match r.next(&mut member)? {
            '{' if r.marked() => {
                depth += 1;
                member.push('{');
            }
            '{' => return None,
            '}' if depth > 0 => {
                depth -= 1;
                member.push('}');
            }
            '}' => {
                end(&mut member);
                return Some((prefix, members));
            }
            ' ' | ',' => end(&mut member),
            c => member.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(label: &str) -> Vec<String> {
        match parse(label) {
            Some(Bus::Vector(m)) => m,
            Some(Bus::Group(p, m)) => std::iter::once(p).chain(m).collect(),
            None => vec![],
        }
    }

    #[test]
    fn buses_are_read_as_kicad_reads_them() {
        assert_eq!(all("D[0..2]"), ["D0", "D1", "D2"]);
        assert_eq!(all("D[2..1]_P"), [""; 0]);
        assert_eq!(all("D[2..1]P"), ["D1P", "D2P"]);
        assert_eq!(all("~{BE[0..1]}"), ["~{BE0}", "~{BE1}"]);
        assert_eq!(all("D_{[1..2]}"), ["D1", "D2"]);
        assert_eq!(all("USB{DP DM}"), ["USB", "DP", "DM"]);
        assert_eq!(all("{A,B[0..3] ~{C}}"), ["", "A", "B[0..3]", "~{C}"]);
        assert_eq!(all("M{\"a b\"}"), ["M", "a\\ b"]);
        for none in [
            "D",
            "D[1]",
            "D[1..1]",
            "~{RST}",
            "A B[0..1]",
            "{A",
            "D[0..4294967295]",
            "D[a..b]",
        ] {
            assert_eq!(parse(none), None, "{none}");
        }
    }

    #[test]
    fn names_are_escaped_and_back() {
        assert_eq!(escape("I/O\n"), "I{slash}O");
        assert_eq!(unescape("I{slash}O ~{RST{slash}} {x} {open"), "I/O ~{RST/} {x} {open");
        assert_eq!(unescape("~{slash}"), "~{slash}");
        assert_eq!(unescape(&"{".repeat(100_000)).len(), 100_000);
    }
}
