//! Changes to a file, kept as new text for ranges of the old one.

use std::ops::Range;

use super::scan::{End, Slot, scan};
use super::tokens::{is_break, is_space, line_end, line_start};
use super::{Node, Tree};
use crate::Error;
use crate::layout::prettify;

/// New text for a range of the old one.
#[derive(Clone, Debug)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

impl Tree {
    /// Puts `text`, which must be one word, string or list, in the place of a node.
    pub fn replace(&mut self, id: u32, text: &str) -> Result<(), Error> {
        let is_list = is_one_list(text)?;
        let node = self.node(id).ok_or(Error::Edit("there is no such place in the file"))?;
        let range = node.span();
        let mut text = if is_list && self.has_tabs() {
            self.laid_out(text, self.depth(id))
        } else {
            text.to_owned()
        };
        // Words that touched only because of their quotes must not run together.
        if self.is_word_part(range.start.checked_sub(1)) {
            text.insert(0, ' ');
        }
        if self.is_word_part(Some(range.end)) {
            text.push(' ');
        }
        self.edit(range, text)
    }

    /// Takes a node out, with the space in front of it.
    pub fn remove(&mut self, id: u32) -> Result<(), Error> {
        let node = self.node(id).ok_or(Error::Edit("there is no such place in the file"))?;
        let Edit { range, text } = self.removal(node);
        self.edit(range, text)
    }

    /// What it takes to take a node out, with the space in front of it.
    pub(crate) fn removal(&self, node: Node) -> Edit {
        let Range { mut start, end } = node.span();
        while start > 0 && is_space(self.text[start - 1]) {
            start -= 1;
        }
        let line = line_start(&self.text, start);
        let follows_comment = self.text[line..start].iter().find(|&&b| !is_space(b)) == Some(&b'#');
        if follows_comment {
            start = line_end(&self.text, start) + 1;
        }
        let would_join = self.is_word_part(start.checked_sub(1)) && self.is_word_part(Some(end));
        let gap = if would_join && !follows_comment { " " } else { "" };
        Edit {
            range: start..end,
            text: gap.to_owned(),
        }
    }

    /// Carries out very many edits, of which none may touch another or what was edited before. One at a time would
    /// take the longer the more there are.
    pub(crate) fn edit_all(&mut self, edits: Vec<Edit>) -> Result<(), Error> {
        self.edits.extend(edits);
        self.edits.sort_by_key(|e| (e.range.start, e.range.end));
        let overlap = |pair: &[Edit]| pair[1].range.start < pair[0].range.end;
        if self.edits.windows(2).any(overlap) {
            return Err(Error::Edit("two changes were for the same place in the file"));
        }
        Ok(())
    }

    /// Adds `text`, which must be one word, string or list, to the list `parent`: after its child
    /// `after`, or at its end.
    pub fn insert(&mut self, parent: u32, after: Option<u32>, text: &str) -> Result<(), Error> {
        let is_list = is_one_list(text)?;
        let list = self
            .node(parent)
            .filter(|n| n.is_list())
            .ok_or(Error::Edit("there is no such list in the file"))?;
        let previous = match after {
            Some(id) => list.children().find(|c| c.id == id),
            None => list.children().last(),
        };
        let Some(previous) = previous else {
            return Err(Error::Edit("there is no such place in the list"));
        };
        let at = previous.span().end;
        let text = if is_list {
            self.list_after(previous, list, text)
        } else {
            format!(" {text}")
        };
        self.edit(at..at, text)
    }

    /// The text of a new list with the space before it, laid out like the lists around it.
    fn list_after(&self, previous: Node, parent: Node, text: &str) -> String {
        let newline = self.newline();
        let is_library_table = parent.head().ends_with(b"lib_table");
        // Follow the list before it, or else the one after it.
        let next = parent.children().find(|c| c.id > previous.id);
        let sibling = [Some(previous), next].into_iter().flatten().find(|n| n.is_list());
        let indent = sibling.and_then(|sibling| self.indent_of(sibling));
        // KiCad 9 did not indent the areas of teardrops, so counting lists is not enough.
        let tabs = indent.as_ref().filter(|indent| indent.bytes().all(|b| b == b'\t'));
        let depth = tabs.map_or_else(|| self.depth(parent.id) + 1, String::len);
        let text = if self.has_tabs() && !is_library_table {
            self.laid_out(text, depth)
        } else {
            text.to_owned()
        };
        if sibling.is_some() {
            return match indent {
                Some(indent) => format!("{newline}{indent}{text}"),
                None => format!(" {text}"),
            };
        }
        if !self.has_tabs() {
            return format!(" {text}");
        }
        let tabs = "\t".repeat(depth);
        let rest = &self.text[previous.span().end..parent.span().end];
        // A parent on one line needs a line of its own for its closing bracket.
        let tail = if next.is_none() && !rest.contains(&b'\n') {
            format!("{newline}{}", &tabs[1..])
        } else {
            String::new()
        };
        format!("{newline}{tabs}{text}{tail}")
    }

    /// The space in front of a node that is the first thing on its line.
    fn indent_of(&self, node: Node) -> Option<String> {
        let start = node.span().start;
        let before = &self.text[line_start(&self.text, start)..start];
        let is_first = start > 0 && before.iter().all(|b| matches!(b, b' ' | b'\t'));
        is_first.then(|| String::from_utf8_lossy(before).into_owned())
    }

    fn laid_out(&self, text: &str, depth: usize) -> String {
        prettify(text, depth).replace('\n', self.newline())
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
        let holds = |slot: &&Slot| matches!(slot.end(), End::Slot(after) if after > id);
        self.slots[..id as usize].iter().filter(holds).count()
    }

    /// Whether a word next to this place would become part of what is there.
    fn is_word_part(&self, at: Option<usize>) -> bool {
        at.and_then(|at| self.text.get(at)).is_some_and(|&b| !is_break(b))
    }
}

/// Checks text for an edit. Says whether it is a list.
fn is_one_list(text: &str) -> Result<bool, Error> {
    let wrapped = format!("({text}\n)").into_bytes();
    let bad = Error::Edit("the new text is not one word, string or list");
    let Ok((slots, None)) = scan(&wrapped) else {
        return Err(bad);
    };
    let Some(first) = slots.get(1) else { return Err(bad) };
    let (is_list, next) = match first.end() {
        End::Slot(next) => (true, next),
        End::Byte(_) => (false, 2),
    };
    let is_last = |list: &Slot| matches!(list.end(), End::Slot(end) if end == next);
    if next as usize == slots.len() && is_last(&slots[0]) && text.trim() == text {
        Ok(is_list)
    } else {
        Err(bad)
    }
}
