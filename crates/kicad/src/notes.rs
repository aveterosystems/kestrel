//! What a file holds that the model does not, or not exactly.

use std::collections::HashMap;
use std::fmt;

use crate::{Node, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoteKind {
    /// Part of the file contradicts the rest or is missing, so it was left out.
    Problem,
    /// Not a word this crate knows, so perhaps from a newer KiCad.
    Unknown,
    /// Known, but the model has no place for it.
    LeftOut,
    /// In the model, but not exactly as KiCad has it.
    Approximate,
}

/// Something in a file that did not make it into the model, or not exactly. The file itself keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    /// The word KiCad's file uses, or a short description.
    pub what: String,
    pub count: usize,
    /// Where the first one is, from 1. 0 when it is not in one place.
    pub line: usize,
    /// For a schematic, a place in [`crate::LoadedSchematic::files`]. For a board, 0.
    pub file: usize,
}

impl Note {
    pub(crate) fn of_project() -> Self {
        Self {
            kind: NoteKind::Problem,
            what: "the project file, which cannot be read".into(),
            count: 1,
            line: 0,
            file: 0,
        }
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            NoteKind::Problem => "Left out as wrong",
            NoteKind::Unknown => "Not understood",
            NoteKind::LeftOut => "Not used",
            NoteKind::Approximate => "Not shown exactly",
        };
        write!(f, "{kind}: {}", self.what)?;
        // What belongs to no one place has no line.
        if self.line == 0 {
            return Ok(());
        }
        write!(f, " (line {}", self.line)?;
        match self.count {
            0 | 1 => write!(f, ")"),
            n => write!(f, " and {} more)", n - 1),
        }
    }
}

/// Collects notes while a tree is read. Each thread has its own.
#[derive(Default)]
pub(crate) struct Notes<'a> {
    found: HashMap<(NoteKind, &'a [u8]), (usize, u32)>,
}

impl<'a> Notes<'a> {
    pub fn add(&mut self, kind: NoteKind, what: &'a [u8], at: Node) {
        self.count(kind, what, 1, at.id());
    }

    fn count(&mut self, kind: NoteKind, what: &'a [u8], count: usize, at: u32) {
        let entry = self.found.entry((kind, what)).or_insert((0, at));
        entry.0 += count;
        entry.1 = entry.1.min(at);
    }

    pub fn problem(&mut self, what: &'static str, at: Node) {
        self.add(NoteKind::Problem, what.as_bytes(), at);
    }

    pub fn approximate(&mut self, what: &'static str, at: Node) {
        self.add(NoteKind::Approximate, what.as_bytes(), at);
    }

    /// Known to KiCad, but not to the model.
    pub fn left_out(&mut self, node: Node<'a>) {
        self.add(NoteKind::LeftOut, node.word(), node);
    }

    /// For the end of a `match`: a word nothing before it knew.
    pub fn unknown(&mut self, node: Node<'a>) {
        // These say who made an item and when, or name it, and change nothing about the design.
        const QUIET: &str = "uuid tstamp tedit id generator generator_version status version locked";
        let word = node.word();
        if !QUIET.split(' ').any(|q| q.as_bytes() == word) {
            self.add(NoteKind::Unknown, word, node);
        }
    }

    pub fn merge(&mut self, other: Self) {
        for ((kind, what), (count, at)) in other.found {
            self.count(kind, what, count, at);
        }
    }

    pub fn finish(self, tree: &Tree, file: usize) -> Vec<Note> {
        let note = |((kind, what), (count, at)): ((NoteKind, &[u8]), (usize, u32))| Note {
            kind,
            what: String::from_utf8_lossy(what).into_owned(),
            count,
            line: tree.node(at).map_or(0, Node::line),
            file,
        };
        let mut notes: Vec<Note> = self.found.into_iter().map(note).collect();
        notes.sort_by(|a, b| (a.kind, a.line, &a.what).cmp(&(b.kind, b.line, &b.what)));
        notes
    }
}
