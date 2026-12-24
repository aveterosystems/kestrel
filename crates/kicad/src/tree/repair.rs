//! Puts brackets and quotes of a damaged file right.

use std::fmt;
use std::ops::Range;

use super::tokens::{Token, has_many_roots, token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairKind {
    AddedOpening,
    AddedClosing,
    RemovedClosing,
    ClosedText,
    IgnoredEnd,
}

/// Something put right so that a damaged file could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repair {
    /// In the file as it was found, from 1.
    pub line: usize,
    pub kind: RepairKind,
}

impl fmt::Display for Repair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            RepairKind::AddedOpening => "added a missing opening bracket",
            RepairKind::AddedClosing => "added a missing closing bracket",
            RepairKind::RemovedClosing => "removed a stray closing bracket",
            RepairKind::IgnoredEnd => "ignored what follows the last closing bracket",
            RepairKind::ClosedText => "closed a text that ran past the end of its line",
        };
        write!(f, "Line {}: {what}", self.line)
    }
}

/// Lists that KiCad only ever writes straight inside the outermost one.
fn is_top_item(word: &[u8]) -> bool {
    const ITEMS: &str = "footprint module segment arc via gr_line gr_arc gr_circle gr_rect gr_poly gr_curve gr_text \
         gr_text_box pad fp_line fp_arc fp_circle fp_rect fp_poly fp_text model wire bus junction no_connect label \
         global_label hierarchical_label sheet sheet_instances symbol_instances embedded_fonts";
    ITEMS.split(' ').any(|item| item.as_bytes() == word)
}

struct Repairer<'a> {
    text: &'a [u8],
    resync: bool,
    /// Whether the file is a row of lists instead of one.
    has_many_roots: bool,
    out: Vec<u8>,
    repairs: Vec<Repair>,
    /// How many lists are open.
    depth: usize,
    line: usize,
    /// What the first line inside the outermost list is indented with.
    indent: Option<&'a [u8]>,
}

/// Gives the text put right, and what was done to it. With `resync`, a line that starts an item of
/// the outermost list at that list's own indentation closes whatever was still open.
pub(super) fn repair(text: &[u8], resync: bool) -> (Vec<u8>, Vec<Repair>) {
    let mut repairer = Repairer {
        text,
        resync,
        has_many_roots: has_many_roots(text),
        out: Vec::with_capacity(text.len() + 64),
        repairs: Vec::new(),
        depth: 0,
        line: 1,
        indent: None,
    };
    let mut at = 0;
    // Where the last token ended when it was a closing bracket.
    let mut closed = None;
    loop {
        let (kind, range) = token(text, at);
        let gap = &text[at..range.start];
        repairer.line += gap.iter().filter(|&&b| b == b'\n').count();
        at = range.end;
        let mut has_closed = false;
        match kind {
            Token::End => {
                repairer.close(repairer.depth);
                repairer.out.extend_from_slice(gap);
                return (repairer.out, repairer.repairs);
            }
            Token::Open => repairer.opening(gap, at),
            Token::Close => has_closed = repairer.closing(gap, at),
            Token::Word | Token::Unclosed => {
                repairer.out.extend_from_slice(gap);
                repairer.word(range.clone(), kind, closed == Some(range.start));
            }
        }
        closed = has_closed.then_some(at);
    }
}

impl<'a> Repairer<'a> {
    fn note(&mut self, kind: RepairKind) {
        self.repairs.push(Repair { line: self.line, kind });
    }

    /// Adds `count` closing brackets that are missing.
    fn close(&mut self, count: usize) {
        (0..count).for_each(|_| self.note(RepairKind::AddedClosing));
        self.out.resize(self.out.len() + count, b')');
        self.depth -= count;
    }

    /// An opening bracket. `gap` is the space before it, and `at` where the text goes on after it.
    fn opening(&mut self, gap: &'a [u8], at: usize) {
        if let Some(line_end) = gap.iter().rposition(|&b| b == b'\n') {
            let indent = &gap[line_end + 1..];
            let (_, head) = token(self.text, at);
            if self.depth == 1 && self.indent.is_none() {
                self.indent = Some(indent);
            } else if self.resync && self.depth > 1 && self.indent == Some(indent) && is_top_item(&self.text[head]) {
                self.close(self.depth - 1);
            }
        }
        self.out.extend_from_slice(gap);
        self.out.push(b'(');
        self.depth += 1;
    }

    /// A closing bracket, which is dropped if nothing is open or if more follows the outermost
    /// list. Says whether it was kept.
    fn closing(&mut self, gap: &[u8], at: usize) -> bool {
        self.out.extend_from_slice(gap);
        let ends_early =
            self.depth == 1 && !self.has_many_roots && self.resync && !matches!(token(self.text, at).0, Token::End);
        if self.depth == 0 || ends_early {
            self.note(RepairKind::RemovedClosing);
            return false;
        }
        self.out.push(b')');
        self.depth -= 1;
        true
    }

    /// A word or string. One straight after a closing bracket has lost its opening one.
    fn word(&mut self, range: Range<usize>, kind: Token, follows_closing: bool) {
        let word = &self.text[range];
        let is_name = word.iter().all(|b| b.is_ascii_lowercase() || *b == b'_');
        if follows_closing && is_name {
            self.note(RepairKind::AddedOpening);
            self.out.push(b'(');
            self.depth += 1;
        }
        if kind != Token::Unclosed {
            self.out.extend_from_slice(word);
            return;
        }
        self.note(RepairKind::ClosedText);
        let kept = word.strip_suffix(b"\r").unwrap_or(word);
        self.out.extend_from_slice(kept);
        let slashes = kept.iter().rev().take_while(|&&b| b == b'\\').count();
        self.out
            .extend_from_slice(if slashes % 2 == 1 { b"\\\"" } else { b"\"" });
        self.out.extend_from_slice(&word[kept.len()..]);
    }
}
