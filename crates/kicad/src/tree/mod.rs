//! A file as a tree of brackets, words and strings that points into the text it was read from.
//!
//! The text is never rebuilt, so what was not edited comes back byte for byte.
//!
//! - this file: [`Tree`], which reads a file and gives it back
//! - [`node`]: one list, word or string, and what it says
//! - [`edits`]: changes to the file
//! - [`tokens`]: the rules for what is a bracket, a word, a string or a comment
//! - [`scan`]: the list of brackets and words in undamaged text
//! - [`repair`]: puts a damaged file right

mod edits;
mod node;
mod repair;
mod scan;
#[cfg(test)]
mod tests;
mod tokens;

use std::borrow::Cow;
use std::path::Path;

use crate::Error;

pub(crate) use edits::Edit;
pub use node::{Children, Node};
use repair::repair;
pub use repair::{Repair, RepairKind};
use scan::{Slot, TOO_LARGE, scan};
pub(crate) use tokens::head_and_version;
use tokens::{Token, line_of, token};

#[derive(Clone, Debug)]
pub struct Tree {
    pub(crate) text: Vec<u8>,
    slots: Vec<Slot>,
    repairs: Vec<Repair>,
    /// The bytes as they were found, kept only when `text` had to be repaired.
    damaged: Option<Vec<u8>>,
    /// In file order, never overlapping.
    edits: Vec<Edit>,
}

impl Tree {
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::parse(std::fs::read(path).map_err(|e| Error::file(path, e))?).map_err(|e| e.at(path))
    }

    /// Reads the text of a file, putting missing or stray brackets and quotes right if it must.
    pub fn parse(text: Vec<u8>) -> Result<Self, Error> {
        let found = scan(&text);
        if let Ok((slots, None)) = found {
            return Ok(Self::new(text, slots, Vec::new()));
        }
        // Text that does not even start as a list was never one of these files.
        if starts_as_list(&text) && text.len() < TOO_LARGE {
            // Brackets that only balance by adding or dropping closing ones are better placed below.
            let is_guess = |r: &Repair| matches!(r.kind, RepairKind::AddedClosing | RepairKind::RemovedClosing);
            let sure = Self::repaired(&text, false).filter(|tree| !tree.repairs.iter().any(is_guess));
            if let Some(mut tree) = sure {
                tree.damaged = Some(text);
                return Ok(tree);
            }
            if let Ok((slots, Some(at))) = found {
                let line = line_of(&text, at);
                let kind = RepairKind::IgnoredEnd;
                return Ok(Self::new(text, slots, vec![Repair { line, kind }]));
            }
            if let Some(mut tree) = Self::repaired(&text, true) {
                tree.damaged = Some(text);
                return Ok(tree);
            }
        }
        let (at, why) = found.err().unwrap_or_default();
        Err(Error::Damaged {
            line: line_of(&text, at),
            why,
        })
    }

    fn new(text: Vec<u8>, slots: Vec<Slot>, repairs: Vec<Repair>) -> Self {
        Self {
            text,
            slots,
            repairs,
            damaged: None,
            edits: Vec::new(),
        }
    }

    /// `None` when the text still cannot be read after the repair.
    fn repaired(text: &[u8], resync: bool) -> Option<Self> {
        let (fixed, repairs) = repair(text, resync);
        match scan(&fixed) {
            Ok((slots, None)) => Some(Self::new(fixed, slots, repairs)),
            _ => None,
        }
    }

    /// What had to be put right to read the file, in file order.
    pub fn repairs(&self) -> &[Repair] {
        &self.repairs
    }

    /// The file with its edits. A damaged file that was not edited comes back as it was found.
    pub fn to_bytes(&self) -> Cow<'_, [u8]> {
        if self.edits.is_empty() {
            return Cow::Borrowed(self.damaged.as_deref().unwrap_or(&self.text));
        }
        let mut out = Vec::with_capacity(self.text.len() + 4096);
        let mut at = 0;
        for edit in &self.edits {
            out.extend_from_slice(&self.text[at..edit.range.start]);
            out.extend_from_slice(edit.text.as_bytes());
            at = edit.range.end;
        }
        out.extend_from_slice(&self.text[at..]);
        Cow::Owned(out)
    }

    pub(crate) fn is_edited(&self) -> bool {
        !self.edits.is_empty()
    }

    /// The outermost lists. Every file but a rule file has just one.
    pub fn top(&self) -> Children<'_> {
        Children {
            tree: self,
            at: 0,
            end: self.slots.len() as u32,
        }
    }

    /// The first outermost list, or an empty one if the file is empty.
    pub fn root(&self) -> Node<'_> {
        Node { tree: self, id: 0 }
    }

    /// The node with the number that [`Node::id`] gave.
    pub fn node(&self, id: u32) -> Option<Node<'_>> {
        ((id as usize) < self.slots.len()).then_some(Node { tree: self, id })
    }

    /// The format version the file states, or 0.
    pub fn version(&self) -> u32 {
        let root = self.root();
        let node = if root.head() == b"version" {
            Some(root)
        } else {
            root.get("version")
        };
        node.and_then(|n| n.arg(0)).and_then(Node::integer).unwrap_or(0) as u32
    }
}

fn starts_as_list(text: &[u8]) -> bool {
    let (first, open) = token(text, 0);
    first == Token::Open && token(text, open.end).0 == Token::Word
}
