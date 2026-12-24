//! The text of one item, to be changed without a look at the rest of the file.

use ecad_model::{Nm, Point};

use crate::{Error, Node, Tree, length, number, quote};

/// A small tree of its own for one item. Edits are given with the nodes of the whole file.
///
/// Every edit of a [`Tree`] looks at all edits before it, so a tree for each item keeps saving quick when
/// thousands of items change.
pub(super) struct Fragment {
    tree: Tree,
    /// What to take from a node's number to get its number here.
    offset: u32,
    /// How much was put round the item so that it stands as deep as in the file.
    before: usize,
}

const AFTER: &str = "\n)";

impl Fragment {
    /// `node` is a list inside the outermost one.
    pub fn of(tree: &Tree, node: Node) -> Result<Self, Error> {
        let span = node.span();
        let space = tree.text[..span.start]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_whitespace());
        let space = &tree.text[span.start - space.count()..span.start];
        let mut text = b"(kicad_pcb".to_vec();
        text.extend_from_slice(if space.is_empty() { b" " } else { space });
        let before = text.len();
        text.extend_from_slice(&tree.text[span]);
        text.extend_from_slice(AFTER.as_bytes());
        Ok(Self {
            tree: Tree::parse(text)?,
            // Here the outermost list is 0 and its first word 1.
            offset: node.id() - 2,
            before,
        })
    }

    fn id(&self, node: Node) -> u32 {
        node.id() - self.offset
    }

    /// Puts another word, string or list in the place of a node.
    pub fn replace(&mut self, node: Node, text: &str) -> Result<(), Error> {
        if !node.is_list() && node.raw() == text.as_bytes() {
            return Ok(());
        }
        self.tree.replace(self.id(node), text)
    }

    pub fn remove(&mut self, node: Node) -> Result<(), Error> {
        self.tree.remove(self.id(node))
    }

    /// Adds to the list `parent`, after the last thing in it that starts with one of the words `after`, or
    /// else after the words it starts with.
    pub fn insert(&mut self, parent: Node, after: &[&str], text: &str) -> Result<(), Error> {
        let listed = |n: &Node| after.iter().any(|a| n.word() == a.as_bytes());
        let place = parent.args().filter(listed).last();
        let place = place.or_else(|| parent.children().take_while(|n| !n.is_list()).last());
        self.insert_after(parent, place, text)
    }

    pub fn insert_after(&mut self, parent: Node, place: Option<Node>, text: &str) -> Result<(), Error> {
        self.tree.insert(self.id(parent), place.map(|n| self.id(n)), text)
    }

    /// Writes a place into a list that starts with one, leaving alone what is right already.
    pub fn point(&mut self, list: Node, p: Point) -> Result<(), Error> {
        self.length(list, 0, p.x)?;
        self.length(list, 1, p.y)
    }

    /// Writes the length that stands at place `n` of a list.
    pub fn length(&mut self, list: Node, n: usize, value: Nm) -> Result<(), Error> {
        match list.arg(n) {
            Some(old) if old.length() == Some(value) => Ok(()),
            Some(old) => self.replace(old, &length(value)),
            None => Err(super::UNSAVED),
        }
    }

    /// Gives a setting such as `(width 0.2)` a new length, and adds it after one of `after` if it is not there.
    pub fn setting(&mut self, parent: Node, name: &str, after: &[&str], value: Nm) -> Result<(), Error> {
        match parent.get(name) {
            Some(list) if list.arg(0).is_some() => self.length(list, 0, value),
            _ => self.insert(parent, after, &format!("({name} {})", length(value))),
        }
    }

    /// Gives a setting such as `(path "/1")` other words, adds it after one of `after`, or takes it out.
    pub fn word(&mut self, parent: Node, name: &str, after: &[&str], words: Option<&str>) -> Result<(), Error> {
        match (parent.get(name), words) {
            (Some(list), None) => self.remove(list),
            (None, None) => Ok(()),
            (old, Some(words)) => match old.and_then(|list| list.arg(0)) {
                Some(old) => self.replace(old, &quote(words)),
                None => self.insert(parent, after, &format!("({name} {})", quote(words))),
            },
        }
    }

    /// Puts whole new text in the place of a list, which must not have been changed inside.
    pub fn swap(&mut self, node: Node, text: String) -> Result<(), Error> {
        let here = self.tree.node(self.id(node)).ok_or(super::UNSAVED)?.span();
        self.tree.edit(here, text)
    }

    /// Writes an angle behind the two numbers of a place. Without one there it was zero.
    pub fn angle(&mut self, at: Node, angle: f64) -> Result<(), Error> {
        match at.arg(2).filter(|a| a.number().is_some()) {
            Some(old) => self.replace(old, &number(angle)),
            None if angle == 0.0 => Ok(()),
            None => self.insert_after(at, at.arg(1), &number(angle)),
        }
    }

    pub fn finish(self) -> Result<String, Error> {
        let text = self.tree.to_bytes();
        let text = text[self.before..text.len() - AFTER.len()].to_vec();
        String::from_utf8(text).map_err(|_| Error::Edit("the item has text that is not Unicode"))
    }
}
