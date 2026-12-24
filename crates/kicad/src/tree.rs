//! A file as a tree of brackets, words and strings that points into the text it was read from.
//!
//! The text is never rebuilt, so what was not edited comes back byte for byte. The token rules
//! follow KiCad's `common/dsnlexer.cpp`.

use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;

use ecad_model::Nm;

use crate::{Error, format};

const LIST: u32 = 1 << 31;

/// One bracket or word, in the order they stand in the file.
#[derive(Clone, Copy, Debug)]
struct Slot {
    start: u32,
    /// For a list, the slot after everything in it, with `LIST` set. For a word, the byte it ends at.
    end: u32,
}

/// New text for a range of the old one.
#[derive(Clone, Debug)]
struct Edit {
    range: Range<usize>,
    text: String,
}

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

impl std::fmt::Display for Repair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Word,
    /// A string with no closing quote on its line.
    Unclosed,
    End,
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t' | 0)
}

fn is_break(b: u8) -> bool {
    is_space(b) || b == b'(' || b == b')'
}

/// Whether nothing but space stands between `at` and the start of its line.
fn starts_line(text: &[u8], at: usize) -> bool {
    let before = text[..at].iter().rev().find(|&&b| b == b'\n' || !is_space(b));
    before.is_none_or(|&b| b == b'\n')
}

fn line_end(text: &[u8], from: usize) -> usize {
    text[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |n| from + n)
}

/// The next token at or after `at`, and where it is.
#[inline]
fn token(text: &[u8], mut at: usize) -> (Token, Range<usize>) {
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

fn line_of(text: &[u8], at: usize) -> usize {
    1 + text[..at].iter().filter(|&&b| b == b'\n').count()
}

/// Files that hold a row of lists instead of one start with their version.
fn has_many_roots(text: &[u8]) -> bool {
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

/// A byte position and what is wrong there.
type Fault = (usize, &'static str);

/// Reads undamaged text. Also gives the place where the file ends early, if other text follows, which
/// KiCad ignores.
fn scan(text: &[u8]) -> Result<(Vec<Slot>, Option<usize>), Fault> {
    if text.len() >= LIST as usize {
        return Err((0, "the file is larger than 2 GB"));
    }
    let mut slots: Vec<Slot> = Vec::with_capacity(text.len() / 6);
    let mut open: Vec<u32> = Vec::new();
    let many = has_many_roots(text);
    let mut at = 0;
    loop {
        let (kind, range) = token(text, at);
        at = range.end;
        if open.is_empty() && !slots.is_empty() && !many && kind != Token::End && !text[range.start..].contains(&b'(') {
            return Ok((slots, Some(range.start)));
        }
        match kind {
            Token::Open => {
                if open.is_empty() && !many && !slots.is_empty() {
                    return Err((range.start, "there is more after the last closing bracket"));
                }
                open.push(slots.len() as u32);
                slots.push(Slot {
                    start: range.start as u32,
                    end: LIST,
                });
            }
            Token::Close => {
                let Some(list) = open.pop() else {
                    return Err((range.start, "there is a closing bracket too many"));
                };
                slots[list as usize].end = LIST | slots.len() as u32;
            }
            Token::Word if open.is_empty() => return Err((range.start, "there is text outside the brackets")),
            Token::Word => slots.push(Slot {
                start: range.start as u32,
                end: range.end as u32,
            }),
            Token::Unclosed => return Err((range.start, "a text has no closing quote")),
            Token::End => break,
        }
    }
    match open.last() {
        Some(&list) => Err((slots[list as usize].start as usize, "a closing bracket is missing")),
        None => Ok((slots, None)),
    }
}

/// Lists that KiCad only ever writes straight inside the outermost one.
fn is_top_item(word: &[u8]) -> bool {
    const ITEMS: &str = "footprint module segment arc via gr_line gr_arc gr_circle gr_rect gr_poly gr_curve gr_text \
         gr_text_box pad fp_line fp_arc fp_circle fp_rect fp_poly fp_text model wire bus junction no_connect label \
         global_label hierarchical_label sheet sheet_instances symbol_instances embedded_fonts";
    ITEMS.split(' ').any(|item| item.as_bytes() == word)
}

/// Puts brackets and quotes right. With `resync`, a line that starts an item of the outermost list
/// at that list's own indentation closes whatever was still open.
fn repair(text: &[u8], resync: bool) -> (Vec<u8>, Vec<Repair>) {
    let many = has_many_roots(text);
    let mut out = Vec::with_capacity(text.len() + 64);
    let mut repairs = Vec::new();
    let (mut depth, mut at, mut line) = (0usize, 0, 1);
    let mut indent: Option<&[u8]> = None;
    // Where the last token ended when it was a closing bracket.
    let mut closed = None;
    loop {
        let (kind, range) = token(text, at);
        line += text[at..range.start].iter().filter(|&&b| b == b'\n').count();
        let mut note = |kind| repairs.push(Repair { line, kind });
        let gap = &text[at..range.start];
        at = range.end;
        let word = &text[range.clone()];
        let mut close = false;
        match kind {
            Token::End => {
                (0..depth).for_each(|_| note(RepairKind::AddedClosing));
                out.resize(out.len() + depth, b')');
                out.extend_from_slice(gap);
                return (out, repairs);
            }
            Token::Open => {
                if let Some(start) = gap.iter().rposition(|&b| b == b'\n').map(|n| &gap[n + 1..]) {
                    let (_, head) = token(text, at);
                    let first = depth == 1 && indent.is_none();
                    if first {
                        indent = Some(start);
                    } else if resync && depth > 1 && indent == Some(start) && is_top_item(&text[head]) {
                        (1..depth).for_each(|_| note(RepairKind::AddedClosing));
                        out.resize(out.len() + depth - 1, b')');
                        depth = 1;
                    }
                }
                out.extend_from_slice(gap);
                out.push(b'(');
                depth += 1;
            }
            Token::Close => {
                out.extend_from_slice(gap);
                let last = depth == 1 && !many && resync && !matches!(token(text, at).0, Token::End);
                if depth == 0 || last {
                    note(RepairKind::RemovedClosing);
                } else {
                    out.push(b')');
                    depth -= 1;
                    close = true;
                }
            }
            Token::Word | Token::Unclosed => {
                out.extend_from_slice(gap);
                let bare = word.iter().all(|b| b.is_ascii_lowercase() || *b == b'_');
                if closed == Some(range.start) && bare {
                    note(RepairKind::AddedOpening);
                    out.push(b'(');
                    depth += 1;
                }
                let kept = word.strip_suffix(b"\r").unwrap_or(word);
                if kind == Token::Unclosed {
                    note(RepairKind::ClosedText);
                    out.extend_from_slice(kept);
                    let slashes = kept.iter().rev().take_while(|&&b| b == b'\\').count();
                    out.extend_from_slice(if slashes % 2 == 1 { b"\\\"" } else { b"\"" });
                    out.extend_from_slice(&word[kept.len()..]);
                } else {
                    out.extend_from_slice(word);
                }
            }
        }
        closed = close.then_some(at);
    }
}

impl Tree {
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::parse(std::fs::read(path).map_err(|e| Error::file(path, e))?).map_err(|e| e.at(path))
    }

    /// Reads the text of a file, putting missing or stray brackets and quotes right if it must.
    pub fn parse(text: Vec<u8>) -> Result<Self, Error> {
        let whole = |text, slots, repairs, damaged| Self {
            text,
            slots,
            repairs,
            damaged,
            edits: Vec::new(),
        };
        let found = scan(&text);
        if let Ok((slots, None)) = found {
            return Ok(whole(text, slots, Vec::new(), None));
        }
        // Text that does not even start as a list was never one of these files.
        let (first, open) = token(&text, 0);
        if first == Token::Open && token(&text, open.end).0 == Token::Word && text.len() < LIST as usize {
            // Brackets that only balance by adding or dropping closing ones are better placed below.
            let guess = |r: &Repair| matches!(r.kind, RepairKind::AddedClosing | RepairKind::RemovedClosing);
            let (fixed, repairs) = repair(&text, false);
            if !repairs.iter().any(guess)
                && let Ok((slots, None)) = scan(&fixed)
            {
                return Ok(whole(fixed, slots, repairs, Some(text)));
            }
            if let Ok((slots, Some(at))) = found {
                let line = line_of(&text, at);
                let kind = RepairKind::IgnoredEnd;
                return Ok(whole(text, slots, vec![Repair { line, kind }], None));
            }
            let (fixed, repairs) = repair(&text, true);
            if let Ok((slots, None)) = scan(&fixed) {
                return Ok(whole(fixed, slots, repairs, Some(text)));
            }
        }
        let (at, why) = found.err().unwrap_or_default();
        Err(Error::Damaged {
            line: line_of(&text, at),
            why,
        })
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

    /// Puts `text`, which must be one word, string or list, in the place of a node.
    pub fn replace(&mut self, id: u32, text: &str) -> Result<(), Error> {
        let is_list = one_node(text)?;
        let node = self.node(id).ok_or(Error::Edit("there is no such place in the file"))?;
        let range = node.span();
        let (before, after) = (
            range.start.checked_sub(1).map(|i| self.text[i]),
            self.text.get(range.end).copied(),
        );
        // Words that touched only because of their quotes must not run together.
        let mut text = if is_list && self.has_tabs() {
            format::prettify(text, self.depth(id)).replace('\n', self.newline())
        } else {
            text.to_owned()
        };
        if before.is_some_and(|b| !is_break(b)) {
            text.insert(0, ' ');
        }
        if after.is_some_and(|b| !is_break(b)) {
            text.push(' ');
        }
        self.edit(range, text)
    }

    /// Takes a node out, with the space in front of it.
    pub fn remove(&mut self, id: u32) -> Result<(), Error> {
        let node = self.node(id).ok_or(Error::Edit("there is no such place in the file"))?;
        let Range { mut start, end } = node.span();
        while start > 0 && is_space(self.text[start - 1]) {
            start -= 1;
        }
        let line = self.text[..start]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |n| n + 1);
        let comment = self.text[line..start].iter().find(|&&b| !is_space(b)) == Some(&b'#');
        if comment {
            start = line_end(&self.text, start) + 1;
        }
        let joins = |i: Option<usize>| i.and_then(|i| self.text.get(i)).is_some_and(|&b| !is_break(b));
        let gap = if !comment && joins(start.checked_sub(1)) && joins(Some(end)) {
            " "
        } else {
            ""
        };
        self.edit(start..end, gap.to_owned())
    }

    /// Adds `text`, which must be one word, string or list, to the list `parent`: after its child
    /// `after`, or at its end.
    pub fn insert(&mut self, parent: u32, after: Option<u32>, text: &str) -> Result<(), Error> {
        let is_list = one_node(text)?;
        let list = self
            .node(parent)
            .filter(|n| n.is_list())
            .ok_or(Error::Edit("there is no such list in the file"))?;
        let place = match after {
            Some(id) => list.children().find(|c| c.id == id),
            None => list.children().last(),
        };
        let Some(place) = place else {
            return Err(Error::Edit("there is no such place in the list"));
        };
        let at = place.span().end;
        let last = list.children().last().is_some_and(|c| c.id == place.id);
        if !is_list {
            return self.edit(at..at, format!(" {text}"));
        }
        let newline = self.newline();
        let library = list.head().ends_with(b"lib_table");
        let depth = self.depth(parent) + 1;
        let pretty = if self.has_tabs() && !library {
            format::prettify(text, depth).replace('\n', newline)
        } else {
            text.to_owned()
        };
        // Follow the list before it, or else the one after it.
        let model = [Some(place), list.children().find(|c| c.id > place.id)];
        let sibling = model.into_iter().flatten().find(|c| c.is_list());
        let indent = |n: Node| {
            let start = n.span().start;
            let line = self.text[..start]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |i| i + 1);
            let own = &self.text[line..start];
            let space = own.iter().take_while(|&&b| b == b' ' || b == b'\t').count();
            (
                String::from_utf8_lossy(&own[..space]).into_owned(),
                space == own.len() && start > 0,
            )
        };
        let edit = match sibling.map(indent) {
            Some((space, true)) => format!("{newline}{space}{pretty}"),
            Some(_) => format!(" {pretty}"),
            None if self.has_tabs() => {
                let tabs = "\t".repeat(depth);
                let close = &self.text[at..list.span().end];
                // The parent was on one line, so its closing bracket needs a line of its own.
                let tail = if last && !close.contains(&b'\n') {
                    format!("{newline}{}", &tabs[1..])
                } else {
                    String::new()
                };
                format!("{newline}{tabs}{pretty}{tail}")
            }
            None => format!(" {pretty}"),
        };
        self.edit(at..at, edit)
    }

    pub(crate) fn edit(&mut self, range: Range<usize>, text: String) -> Result<(), Error> {
        let inside = |e: &Edit| e.range.start >= range.start && e.range.end <= range.end;
        let clash = self.edits.iter().any(|e| {
            let apart = e.range.end <= range.start || e.range.start >= range.end;
            !apart && (range.is_empty() || !inside(e))
        });
        if clash {
            return Err(Error::Edit("that place was already replaced or removed"));
        }
        if !range.is_empty() {
            // What was added just after the node, or just before it, is not part of it.
            self.edits.retain(|e| {
                !inside(e) || (e.range.is_empty() && (e.range.start == range.start || e.range.start == range.end))
            });
        }
        let key = (range.start, range.end);
        let at = self.edits.partition_point(|e| (e.range.start, e.range.end) <= key);
        self.edits.insert(at, Edit { range, text });
        Ok(())
    }

    /// Whether the file is laid out as KiCad 8 and later do it.
    fn has_tabs(&self) -> bool {
        let mut lines = self.text.split(|&b| b == b'\n').skip(1);
        lines
            .find(|l| matches!(l.first(), Some(b' ' | b'\t')))
            .is_none_or(|l| l[0] == b'\t')
    }

    fn newline(&self) -> &'static str {
        match self.text.iter().position(|&b| b == b'\n') {
            Some(n) if n > 0 && self.text[n - 1] == b'\r' => "\r\n",
            _ => "\n",
        }
    }

    /// How many lists a node is in.
    fn depth(&self, id: u32) -> usize {
        let holds = |s: &&Slot| s.end & LIST != 0 && s.end & !LIST > id;
        self.slots[..id as usize].iter().filter(holds).count()
    }
}

/// Checks text for an edit. Says whether it is a list.
fn one_node(text: &str) -> Result<bool, Error> {
    let wrapped = format!("({text}\n)").into_bytes();
    let bad = Error::Edit("the new text is not one word, string or list");
    let Ok((slots, None)) = scan(&wrapped) else {
        return Err(bad);
    };
    let Some(first) = slots.get(1) else { return Err(bad) };
    let is_list = first.end & LIST != 0;
    let next = if is_list { first.end & !LIST } else { 2 };
    if next as usize == slots.len() && slots[0].end & !LIST == next && text.trim() == text {
        Ok(is_list)
    } else {
        Err(bad)
    }
}

/// A list, word or string in a [`Tree`].
#[derive(Clone, Copy)]
pub struct Node<'a> {
    tree: &'a Tree,
    id: u32,
}

/// The nodes of one list, in order.
#[derive(Clone)]
pub struct Children<'a> {
    tree: &'a Tree,
    at: u32,
    end: u32,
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
        // The root of an empty file is an empty list.
        self.tree
            .slots
            .get(self.id as usize)
            .copied()
            .unwrap_or(Slot { start: 0, end: LIST })
    }

    fn after(self) -> u32 {
        let end = self.slot().end;
        if end & LIST != 0 { end & !LIST } else { self.id + 1 }
    }

    pub fn is_list(self) -> bool {
        self.slot().end & LIST != 0
    }

    /// The bytes of a word or string as written, quotes and all. Empty for a list.
    #[inline]
    pub fn raw(self) -> &'a [u8] {
        let s = self.slot();
        if s.end & LIST != 0 {
            &[]
        } else {
            &self.tree.text[s.start as usize..s.end as usize]
        }
    }

    /// Everything from the opening to the closing bracket, before any edit.
    pub fn span(self) -> Range<usize> {
        let s = self.slot();
        let start = s.start as usize;
        if s.end & LIST == 0 {
            return start..s.end as usize;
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
        let mut c = self.children();
        c.next();
        c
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

fn unescape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        i += 1;
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let (skip, base, most) = match raw.get(i) {
            Some(b'x') => (1, 16, 2),
            _ => (0, 8, 3),
        };
        let digit = |b: &u8| (*b as char).to_digit(base);
        let digits: Vec<u32> = raw[(i + skip).min(raw.len())..]
            .iter()
            .take(most)
            .map_while(digit)
            .collect();
        let plain = match raw.get(i) {
            _ if !digits.is_empty() => {
                out.push(digits.iter().fold(0, |v, d| v * base + d) as u8);
                i += skip + digits.len();
                continue;
            }
            Some(b'a') => 7,
            Some(b'b') => 8,
            Some(b'f') => 12,
            Some(b'n') => b'\n',
            Some(b'r') => b'\r',
            Some(b't') => b'\t',
            Some(b'v') => 11,
            Some(&c @ (b'"' | b'\\' | b'x')) => c,
            // KiCad keeps a backslash that escapes nothing.
            _ => {
                out.push(b'\\');
                continue;
            }
        };
        out.push(plain);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(text: &str) -> Tree {
        Tree::parse(text.into()).unwrap()
    }

    fn after(tree: &Tree) -> String {
        String::from_utf8(tree.to_bytes().into_owned()).unwrap()
    }

    const BOARD: &str = "(kicad_pcb\n\t(version 20241229)\n\t# keep (me\n\t(net 0 \"\")\n\t(segment\n\t\t(start 1 2)\n\t\t(width 0.2)\n\t)\n)\n";

    #[test]
    fn words_strings_comments_and_lists_are_told_apart() {
        let t = tree("(a b|c \"d \\\"(e\" f\"g #h\n  # (((\n(i) () )\n# end");
        let words: Vec<_> = t
            .root()
            .children()
            .map(|n| (n.is_list(), n.text().into_owned()))
            .collect();
        let want = [
            (false, "a"),
            (false, "b|c"),
            (false, "d \"(e"),
            (false, "f\"g"),
            (false, "#h"),
            (true, ""),
            (true, ""),
        ];
        assert_eq!(words, want.map(|(l, w)| (l, w.to_owned())));
        assert!(t.repairs().is_empty());
    }

    #[test]
    fn escapes_follow_kicad() {
        let t = tree(r#"(a "\\n" "\n\x41g\101\q\xz")"#);
        assert_eq!(t.root().arg(0).unwrap().text(), "\\n");
        assert_eq!(t.root().arg(1).unwrap().text(), "\nAgA\\qxz");
    }

    #[test]
    fn rule_files_hold_several_lists() {
        let t = tree("(version 1)\n(rule \"a b\")\n");
        assert_eq!((t.top().count(), t.version()), (2, 1));
    }

    /// Damaged text, the same put right, and the repairs with their lines.
    type Case = (&'static str, &'static str, &'static [(usize, RepairKind)]);

    #[test]
    fn damage_is_put_right_and_reported() {
        let cases: &[Case] = &[
            (
                "(a\n (b no)c 0.9)\n)",
                "(a\n (b no)(c 0.9)\n)",
                &[(2, RepairKind::AddedOpening)],
            ),
            ("(a (b 1)", "(a (b 1))", &[(1, RepairKind::AddedClosing)]),
            ("(a\n (b 1)))\n", "(a\n (b 1)))\n", &[(2, RepairKind::IgnoredEnd)]),
            (
                "(a (b 1))\n (c 2))",
                "(a (b 1)\n (c 2))",
                &[(1, RepairKind::RemovedClosing)],
            ),
            ("(a \"b\n (c 1))", "(a \"b\"\n (c 1))", &[(1, RepairKind::ClosedText)]),
            (
                "(a \"b\\\r\n (c 1))",
                "(a \"b\\\\\"\r\n (c 1))",
                &[(1, RepairKind::ClosedText)],
            ),
            (
                "(kicad_pcb\n (net 1)\n (footprint\n  (pad 1\n )\n (segment\n  (width 1)\n )\n)",
                "(kicad_pcb\n (net 1)\n (footprint\n  (pad 1\n ))\n (segment\n  (width 1)\n )\n)",
                &[(6, RepairKind::AddedClosing)],
            ),
        ];
        for (found, fixed, repairs) in cases {
            let t = tree(found);
            assert_eq!(String::from_utf8_lossy(&t.text), *fixed);
            let got: Vec<_> = t.repairs().iter().map(|r| (r.line, r.kind)).collect();
            assert_eq!(&got, repairs, "{found}");
            assert_eq!(after(&t), *found, "an unedited file comes back as it was");
        }
        assert_eq!(tree("# only a comment\n").root().head(), b"");
        for hopeless in ["PCBNEW-BOARD Version 1", ")", "\"", "((", "a (b)"] {
            assert!(
                matches!(Tree::parse(hopeless.into()), Err(Error::Damaged { .. })),
                "{hopeless}"
            );
        }
    }

    #[test]
    fn an_edit_changes_only_its_own_bytes() {
        let mut t = tree(BOARD);
        let segment = t.root().get("segment").unwrap();
        let (id, start, width) = (
            segment.id(),
            segment.get("start").unwrap().id(),
            segment.get("width").unwrap().id(),
        );
        t.replace(width + 2, "0.35").unwrap();
        t.insert(id, None, "(net 1)").unwrap();
        t.insert(start, None, "3").unwrap();
        t.insert(t.root().id(), None, "(gr_line (start 0 0) (stroke (width 1)))")
            .unwrap();
        let want = BOARD
            .replace("0.2)", "0.35)\n\t\t(net 1)")
            .replace("1 2)", "1 2 3)")
            .replace(
                "\t)\n)",
                "\t)\n\t(gr_line\n\t\t(start 0 0)\n\t\t(stroke\n\t\t\t(width 1)\n\t\t)\n\t)\n)",
            );
        assert_eq!(after(&t), want);
        t.remove(id).unwrap();
        assert!(matches!(t.replace(width + 2, "1"), Err(Error::Edit(_))));
        assert!(matches!(t.insert(id, None, "1"), Err(Error::Edit(_))));
        assert!(!after(&t).contains("segment") && after(&t).contains("gr_line"));
    }

    #[test]
    fn a_comment_does_not_swallow_what_follows_a_removal() {
        let mut t = tree(BOARD);
        t.remove(t.root().get("net").unwrap().id()).unwrap();
        assert_eq!(after(&t), BOARD.replace("\t(net 0 \"\")\n", "\n"));
        Tree::parse(after(&t).into()).unwrap();
    }

    #[test]
    fn inserted_text_follows_the_layout_around_it() {
        let mut one_line = tree("(kicad_pcb\n\t(layer \"F.Cu\")\n)");
        let layer = one_line.root().get("layer").unwrap().id();
        one_line.insert(layer, None, "(hide yes)").unwrap();
        assert_eq!(
            after(&one_line),
            "(kicad_pcb\n\t(layer \"F.Cu\"\n\t\t(hide yes)\n\t)\n)"
        );
        let mut old = tree("(module a\r\n  (at 1 2)\r\n  (pad 1 (at 0 0))\r\n)");
        let (root, pad) = (old.root().id(), old.root().get("pad").unwrap().id());
        old.insert(pad, None, "(size 1 1)").unwrap();
        old.insert(root, None, "(tags (b))").unwrap();
        assert_eq!(
            after(&old),
            "(module a\r\n  (at 1 2)\r\n  (pad 1 (at 0 0) (size 1 1))\r\n  (tags (b))\r\n)"
        );
    }

    #[test]
    fn text_that_would_break_the_file_is_refused() {
        let mut t = tree(BOARD);
        for bad in ["", "(a", "a)", "a b", "\"a", "(a) (b)", "# a", ")(", " a"] {
            assert!(matches!(t.replace(1, bad), Err(Error::Edit(_))), "{bad}");
        }
        assert!(t.edits.is_empty());
    }

    #[test]
    fn very_deep_nesting_is_read() {
        let deep = "(a".repeat(300_000) + &")".repeat(300_000);
        assert_eq!(tree(&deep).root().span().len(), deep.len());
        assert_eq!(tree(&"(a".repeat(300_000)).repairs().len(), 300_000);
    }
}
