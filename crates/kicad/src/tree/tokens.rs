//! Splits text into brackets, words and strings, by the rules of KiCad's `common/dsnlexer.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Token {
    Open,
    Close,
    Word,
    /// A string with no closing quote on its line.
    Unclosed,
    End,
}

pub(super) fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t' | 0)
}

pub(super) fn is_break(b: u8) -> bool {
    is_space(b) || b == b'(' || b == b')'
}

/// Whether nothing but space stands between `at` and the start of its line.
fn starts_line(text: &[u8], at: usize) -> bool {
    let before = text[..at].iter().rev().find(|&&b| b == b'\n' || !is_space(b));
    before.is_none_or(|&b| b == b'\n')
}

/// Where the line that `at` is on starts.
pub(super) fn line_start(text: &[u8], at: usize) -> usize {
    text[..at].iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1)
}

pub(super) fn line_end(text: &[u8], from: usize) -> usize {
    text[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |n| from + n)
}

/// The next token at or after `at`, and where it is.
#[inline]
pub(super) fn token(text: &[u8], mut at: usize) -> (Token, Range<usize>) {
    loop {
        while at < text.len() && is_space(text[at]) {
            at += 1;
        }
        if text.get(at) != Some(&b'#') || !starts_line(text, at) {
            break;
        }
        at = line_end(text, at);
    }
    let start = at;
    let kind = match text.get(at) {
        None => Token::End,
        Some(b'(') => {
            at += 1;
            Token::Open
        }
        Some(b')') => {
            at += 1;
            Token::Close
        }
        Some(b'"') => loop {
            at += 1;
            match text.get(at) {
                Some(b'"') => {
                    at += 1;
                    break Token::Word;
                }
                // The line end itself cannot be escaped.
                Some(b'\\') if !matches!(text.get(at + 1), None | Some(b'\n' | b'\r')) => at += 1,
                None | Some(b'\n') => break Token::Unclosed,
                _ => {}
            }
        },
        Some(_) => {
            while at < text.len() && !is_break(text[at]) {
                at += 1;
            }
            Token::Word
        }
    };
    (kind, start..at)
}

/// The line a byte is on, from 1.
pub(super) fn line_of(text: &[u8], at: usize) -> usize {
    1 + text[..at].iter().filter(|&&b| b == b'\n').count()
}

/// Files that hold a row of lists instead of one start with their version.
pub(super) fn has_many_roots(text: &[u8]) -> bool {
    let (open, at) = token(text, 0);
    open == Token::Open && {
        let (_, word) = token(text, at.end);
        &text[word] == b"version"
    }
}

/// What the outermost list starts with and the version it states, without reading the rest.
pub(crate) fn head_and_version(text: &[u8]) -> (&[u8], u32) {
    let (_, open) = token(text, 0);
    let (_, head) = token(text, open.end);
    let (mut at, mut before) = (open.end, &b""[..]);
    for _ in 0..64 {
        let (_, range) = token(text, at);
        let word = &text[range.clone()];
        if before == b"version" {
            let version = std::str::from_utf8(word).ok().and_then(|v| v.parse().ok());
            return (&text[head], version.unwrap_or(0));
        }
        (at, before) = (range.end, word);
    }
    (&text[head], 0)
}

/// What stands between the quotes of a string, with its escapes resolved.
pub(super) fn unescape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let byte = raw[at];
        at += 1;
        if byte == b'\\' {
            let (meant, length) = escaped(&raw[at..]);
            out.push(meant);
            at += length;
        } else {
            out.push(byte);
        }
    }
    out
}

/// The byte that an escape stands for, and how many bytes it takes after its backslash.
fn escaped(after: &[u8]) -> (u8, usize) {
    let (skip, base, most) = match after.first() {
        Some(b'x') => (1, 16, 2),
        _ => (0, 8, 3),
    };
    let digits = after.iter().skip(skip).take(most);
    let digits: Vec<u32> = digits.map_while(|b| (*b as char).to_digit(base)).collect();
    if !digits.is_empty() {
        let code = digits.iter().fold(0, |code, digit| code * base + digit);
        return (code as u8, skip + digits.len());
    }
    let meant = match after.first() {
        Some(b'a') => 7,
        Some(b'b') => 8,
        Some(b'f') => 12,
        Some(b'n') => b'\n',
        Some(b'r') => b'\r',
        Some(b't') => b'\t',
        Some(b'v') => 11,
        Some(&itself @ (b'"' | b'\\' | b'x')) => itself,
        // KiCad keeps a backslash that escapes nothing.
        _ => return (b'\\', 0),
    };
    (meant, 1)
}
