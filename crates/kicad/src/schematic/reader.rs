//! What reading any part of a sheet or symbol library needs.

use std::borrow::Cow;
use std::sync::Arc;

use ecad_model::{Nm, Point};

use crate::notes::Notes;
use crate::values::{new_overbars, shared_text};
use crate::{Node, Tree};

/// The size of text whose file does not say.
pub(super) const DEFAULT_TEXT_SIZE: Nm = 1_270_000;

pub(super) const NEWER: &str = "a newer file format than this version supports";

/// The names KiCad gives a meaning to.
pub(crate) const STANDARD_PROPERTIES: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/// The files beside this one add the reading itself.
pub(super) struct Reader<'a> {
    pub tree: &'a Tree,
    pub version: u32,
    /// The project a schematic belongs to.
    pub project: Cow<'a, str>,
    pub notes: Notes<'a>,
}

/// Whether something is drawn on a sheet, where y points down, or in a symbol, where it points up.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum DrawnIn {
    Sheet,
    Symbol,
}

impl DrawnIn {
    /// From the file to the model, where y always points down.
    pub fn place(self, p: Point) -> Point {
        match self {
            Self::Sheet => p,
            Self::Symbol => Point::new(p.x, -p.y),
        }
    }
}

impl<'a> Reader<'a> {
    pub fn new(tree: &'a Tree) -> Self {
        Self {
            tree,
            version: tree.version(),
            project: Cow::Borrowed(""),
            notes: Notes::default(),
        }
    }

    /// Text that says `~` for nothing, as it did until KiCad 10.
    pub fn value(&self, node: Option<Node<'a>>) -> Arc<str> {
        match node {
            Some(n) if self.version < 20250318 && matches!(n.raw(), b"~" | b"\"~\"") => "".into(),
            Some(n) => shared_text(n),
            None => "".into(),
        }
    }

    /// Text that may have an overbar, which was written in another way before KiCad 6.
    pub fn barred(&self, node: Option<Node<'a>>) -> Arc<str> {
        let text = self.value(node);
        if self.version < 20210606 {
            new_overbars(&text).into()
        } else {
            text
        }
    }

    /// The settings that keep an item out of something, which only symbols have a place for.
    pub fn flag(&mut self, word: Node<'a>) {
        let usual = match word.word() {
            b"exclude_from_sim" | b"dnp" | b"duplicate_pin_numbers_are_jumpers" => !word.is_on(),
            b"in_bom" | b"on_board" | b"in_pos_files" => word.is_on(),
            b"fields_autoplaced" | b"do_not_autoplace" | b"embedded_fonts" => true,
            _ => return self.notes.unknown(word),
        };
        if !usual {
            self.notes.left_out(word);
        }
    }
}

/// What an item says, among the lists that say how it is drawn.
pub(crate) fn words_of(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    node.args().filter(|word| !word.is_list() && word.raw() != b"private")
}

pub(super) fn whole_number(node: Option<Node>, usual: u32) -> u32 {
    let value = node.and_then(|n| n.arg(0)?.integer());
    value.and_then(|v| v.try_into().ok()).unwrap_or(usual)
}

/// Some files write the slash in a name in another way.
pub(crate) fn with_slashes(name: &str) -> Arc<str> {
    name.replace("{slash}", "/").into()
}
