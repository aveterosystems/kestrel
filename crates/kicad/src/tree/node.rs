//! One list, word or string of a file, and what it says.

use std::borrow::Cow;
use std::ops::Range;

use ecad_model::Nm;

use super::Tree;
use super::scan::{End, Slot};
use super::tokens::{Token, line_of, token, unescape};
use crate::format;

/// A list, word or string in a [`Tree`].
#[derive(Clone, Copy)]
pub struct Node<'a> {
    pub(super) tree: &'a Tree,
    pub(super) id: u32,
}

/// The nodes of one list, in order.
#[derive(Clone)]
pub struct Children<'a> {
    pub(super) tree: &'a Tree,
    pub(super) at: u32,
    pub(super) end: u32,
}

impl<'a> Iterator for Children<'a> {
    type Item = Node<'a>;

    #[inline]
    fn next(&mut self) -> Option<Node<'a>> {
        if self.at >= self.end {
            return None;
        }
        let node = Node {
            tree: self.tree,
            id: self.at,
        };
        self.at = node.after();
        Some(node)
    }
}

impl<'a> Node<'a> {
    /// Stays the same whatever is edited, and is what the model keeps as `src`.
    pub fn id(self) -> u32 {
        self.id
    }

    fn slot(self) -> Slot {
        self.tree
            .slots
            .get(self.id as usize)
            .copied()
            .unwrap_or(Slot::EMPTY_LIST)
    }

    /// The number of what follows it, past everything inside.
    fn after(self) -> u32 {
        match self.slot().end() {
            End::Slot(after) => after,
            End::Byte(_) => self.id + 1,
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self.slot().end(), End::Slot(_))
    }

    /// The bytes of a word or string as written, quotes and all. Empty for a list.
    #[inline]
    pub fn raw(self) -> &'a [u8] {
        let slot = self.slot();
        match slot.end() {
            End::Slot(_) => &[],
            End::Byte(end) => &self.tree.text[slot.start as usize..end],
        }
    }

    /// Everything from the opening to the closing bracket, before any edit.
    pub fn span(self) -> Range<usize> {
        let start = self.slot().start as usize;
        if let End::Byte(end) = self.slot().end() {
            return start..end;
        }
        let (mut at, mut depth) = (start, 0);
        loop {
            let (kind, range) = token(&self.tree.text, at);
            at = range.end;
            match kind {
                Token::Open => depth += 1,
                Token::Close => depth -= 1,
                _ => {}
            }
            if depth == 0 || kind == Token::End {
                return start..at;
            }
        }
    }

    /// The bytes of a word, string or whole list as written, before any edit.
    pub(crate) fn source(self) -> &'a [u8] {
        &self.tree.text[self.span()]
    }

    /// Empty for a word.
    #[inline]
    pub fn children(self) -> Children<'a> {
        Children {
            tree: self.tree,
            at: self.id + 1,
            end: self.after(),
        }
    }

    /// The first word of a list, or nothing.
    #[inline]
    pub fn head(self) -> &'a [u8] {
        self.children().next().map_or(&[], Node::raw)
    }

    /// A word itself, or the first word of a list. KiCad writes `hide` in some places and
    /// `(hide yes)` in others.
    #[inline]
    pub fn word(self) -> &'a [u8] {
        if self.is_list() { self.head() } else { self.raw() }
    }

    /// Whether a setting that may stand alone, such as `hide` or `(hide yes)`, is on.
    pub fn is_on(self) -> bool {
        let value = self.arg(0).map(Node::raw);
        !matches!(value, Some(b"no" | b"false"))
    }

    /// What follows the first word of a list.
    #[inline]
    pub fn args(self) -> Children<'a> {
        let mut children = self.children();
        children.next();
        children
    }

    pub fn arg(self, n: usize) -> Option<Node<'a>> {
        self.args().nth(n)
    }

    /// The first list inside this one that starts with `name`.
    pub fn get(self, name: &str) -> Option<Node<'a>> {
        self.all(name).next()
    }

    pub fn all(self, name: &str) -> impl Iterator<Item = Node<'a>> {
        self.args().filter(move |n| n.head() == name.as_bytes())
    }

    /// Whether the list has `word` standing alone in it.
    pub fn has(self, word: &str) -> bool {
        self.args().any(|n| n.raw() == word.as_bytes())
    }

    /// From 1. It counts lines from the start, so it is for messages and not for loops.
    pub fn line(self) -> usize {
        // Repairs never add or take away a line, so this holds for the damaged file too.
        line_of(&self.tree.text, self.slot().start as usize)
    }

    /// The text of a word or string, with its quotes and escapes resolved.
    pub fn text(self) -> Cow<'a, str> {
        let raw = self.raw();
        let Some(inner) = raw.strip_prefix(b"\"").and_then(|r| r.strip_suffix(b"\"")) else {
            return String::from_utf8_lossy(raw);
        };
        if inner.contains(&b'\\') {
            Cow::Owned(String::from_utf8_lossy(&unescape(inner)).into_owned())
        } else {
            String::from_utf8_lossy(inner)
        }
    }

    /// A length in millimetres, as nanometres.
    pub fn length(self) -> Option<Nm> {
        format::parse_length(self.raw())
    }

    pub fn number(self) -> Option<f64> {
        format::parse_number(self.raw())
    }

    pub fn integer(self) -> Option<i64> {
        std::str::from_utf8(self.raw()).ok()?.parse().ok()
    }
}
