//! The names a bus stands for.
//!
//! Ported from KiCad: common/project/net_settings.cpp and common/string_utils.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Copyright (C) 2020 CERN

use ecad_text::unescape;

use crate::names::escape;

/// What a bus label stands for.
#[derive(Debug, PartialEq)]
pub(crate) enum Bus {
    /// `D[0..7]`: every member in full.
    Vector(Vec<String>),
    /// `USB{DP DM}`: the prefix, and the members, which can be buses or aliases themselves.
    Group(String, Vec<String>),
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

fn marks(c: char) -> bool {
    matches!(c, '_' | '^' | '~')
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
}
