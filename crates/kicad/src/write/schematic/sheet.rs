//! One sheet: what became of each item in its file.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::uuid::Uuids;
use super::super::{page, place};
use super::groups::forget;
use super::thing::{Thing, Things};
use super::words::Words;
use super::{UNSAVED, library};
use crate::{Error, LoadedSchematic, Node, Tree};

/// What every part of the work on one sheet needs to know.
pub(super) struct SheetWriter<'a> {
    pub loaded: &'a LoadedSchematic,
    pub edited: &'a Schematic,
    /// The place of the sheet in `edited`.
    pub number: usize,
    /// Its file as it was loaded.
    pub tree: &'a Tree,
    pub old: &'a Sheet,
    pub new: &'a Sheet,
    pub words: Words,
    pub uuids: Uuids,
    pub project: &'a str,
}

/// Where a list with this first word stands among the others in a file.
fn rank(head: &[u8]) -> u8 {
    match head {
        b"version" | b"generator" | b"generator_version" | b"host" | b"uuid" | b"paper" | b"page" | b"title_block" => 0,
        b"lib_symbols" => 1,
        b"bus_alias" => 2,
        b"polyline" | b"arc" | b"circle" | b"rectangle" | b"bezier" => 3,
        b"text" | b"text_box" => 4,
        b"junction" => 5,
        b"no_connect" => 6,
        b"bus_entry" => 7,
        b"wire" | b"bus" => 8,
        b"image" | b"table" => 9,
        b"label" | b"global_label" | b"hierarchical_label" => 10,
        b"rule_area" | b"directive_label" | b"netclass_flag" => 11,
        b"symbol" => 12,
        b"group" => 13,
        b"sheet" => 14,
        _ => 15,
    }
}

impl SheetWriter<'_> {
    /// Whether the top sheet says what the symbols of files without a list of their own are called.
    pub fn top_lists_symbols(&self) -> bool {
        self.loaded
            .files
            .first()
            .is_some_and(|f| !Words::of(&f.tree).has_instances())
    }

    pub fn top_lists_pages(&self) -> bool {
        self.loaded
            .files
            .first()
            .is_some_and(|f| !Words::of(&f.tree).has_pages())
    }

    pub fn write(&self) -> Result<Tree, Error> {
        let (old, new) = (self.old, self.new);
        if old.bus_aliases != new.bus_aliases || old.uuid != new.uuid {
            return Err(UNSAVED);
        }
        let mut tree = self.tree.clone();
        page::change(self.tree, &mut tree, &old.title, &new.title)?;
        let (before, after) = (Things::on(old), Things::on(new));
        if after.has_unnumbered {
            return Err(UNSAVED);
        }
        let mut gone = Vec::new();
        for &src in &before.order {
            let node = node_of(self.tree, src)?;
            let was = &before.by_src[&src];
            match after.by_src.get(&src) {
                None => gone.push(node),
                Some(is) if was == is && !self.has_new_pages(is) => {}
                Some(is) => {
                    let mut fragment = Fragment::of(self.tree, node)?;
                    self.change(&mut fragment, (self.tree, node, src), (old, was), is, false)?;
                    tree.edit(node.span(), fragment.finish()?)?;
                }
            }
        }
        let mut added = Vec::new();
        for &src in after.order.iter().filter(|src| !before.by_src.contains_key(src)) {
            let is = &after.by_src[&src];
            let text = match self.copy(is, src)? {
                Some(text) => text,
                None => self.fresh(is, src)?,
            };
            added.push((rank(head(&text)), text));
        }
        library::change(self, &mut tree)?;
        forget(self.tree, &mut tree, &gone)?;
        place::insert(self.tree, &mut tree, added, rank)?;
        Ok(tree)
    }

    /// Whether a child sheet has other page numbers, or is on a sheet that is used in other places than before.
    fn has_new_pages(&self, thing: &Thing) -> bool {
        let (Thing::Child(child), Some(origin)) = (thing, self.new.origin) else {
            return false;
        };
        let was = self.pages(&self.loaded.schematic, origin as usize, &child.uuid);
        was != self.pages(self.edited, self.number, &child.uuid)
    }

    /// The text of a copy, from that of what it is a copy of. `None` when it is new, or when that one is in a file
    /// of another version, which has other words.
    fn copy(&self, thing: &Thing, src: u32) -> Result<Option<String>, Error> {
        let made = src.checked_sub(MADE).and_then(|n| *self.new.made.get(n as usize)?);
        let Some((file, origin)) = made else {
            return Ok(None);
        };
        let from = self.loaded.files.get(file as usize).ok_or(UNSAVED)?;
        if from.tree.version() != self.words.version {
            return Ok(None);
        }
        let sheet = self.loaded.schematic.sheets.get(file as usize).ok_or(UNSAVED)?;
        let things = Things::on(sheet);
        let was = things.by_src.get(&origin).ok_or(UNSAVED)?;
        let node = node_of(&from.tree, origin)?;
        let mut fragment = Fragment::of(&from.tree, node)?;
        self.change(&mut fragment, (&from.tree, node, src), (sheet, was), thing, true)?;
        let own = match thing {
            Thing::Symbol(s) => Some(&*s.uuid),
            Thing::Child(c) => Some(&*c.uuid),
            _ => None,
        };
        self.uuids.rename(fragment.finish()?, src, own).map(Some)
    }

    /// Changes the text of an item from what it was, on the sheet it was on, to what it is. `src` is the number it
    /// has now, and `tree` the file its text is from.
    fn change(
        &self,
        f: &mut Fragment,
        (tree, node, src): (&Tree, Node, u32),
        (sheet, old): (&Sheet, &Thing),
        new: &Thing,
        is_copy: bool,
    ) -> Result<(), Error> {
        let words = self.words;
        match (old, new) {
            (Thing::Symbol(old), Thing::Symbol(new)) => self.change_symbol(f, node, (sheet, old), new, is_copy),
            (Thing::Wire(old), Thing::Wire(new)) => words.change_wire(f, node, old, new),
            (Thing::Junction(_), Thing::Junction(new)) => words.change_junction(f, node, new),
            (Thing::NoConnect(_), Thing::NoConnect(new)) => super::marks::change_no_connect(f, node, *new),
            (Thing::BusEntry(_), Thing::BusEntry(new)) => super::marks::change_bus_entry(f, node, *new),
            (Thing::Label(old), Thing::Label(new)) => words.change_label(f, node, old, new),
            (Thing::Child(old), Thing::Child(new)) => self.change_child(f, node, (old, new), is_copy),
            (Thing::Drawing(old), Thing::Drawing(new)) => words.change_drawing(f, node, old, new),
            (Thing::Picture(old), Thing::Picture(new)) => words.change_picture(f, node, old, new),
            (Thing::Table(old), Thing::Table(new)) => {
                words.change_table(f, (tree, node), (old, new), (&self.uuids, src))
            }
            _ => Err(UNSAVED),
        }
    }

    fn fresh(&self, thing: &Thing, src: u32) -> Result<String, Error> {
        let mut count = 0;
        let mut name = || {
            count += 1;
            self.uuids.make(src, count - 1)
        };
        let words = self.words;
        Ok(match thing {
            Thing::Symbol(s) => self.symbol(s, &mut name)?,
            Thing::Wire(w) => words.wire(w, &name()),
            Thing::Junction(j) => words.junction(j, &name()),
            Thing::NoConnect(at) => words.no_connect(*at, &name()),
            Thing::BusEntry(ends) => words.bus_entry(*ends, &name()),
            Thing::Label(l) => words.label(l, &name()),
            Thing::Child(c) => self.child(c, &mut name),
            Thing::Drawing(d) => words.drawing(d, &name())?,
            Thing::Picture(p) => words.picture(p, &name()),
            Thing::Table(t) => words.table(t, &mut name),
        })
    }
}

/// The first word in the text of a list.
fn head(text: &str) -> &[u8] {
    let text = text.trim_start_matches('(').as_bytes();
    let end = text.iter().position(|b| b.is_ascii_whitespace());
    &text[..end.unwrap_or(text.len())]
}

fn node_of(tree: &Tree, id: u32) -> Result<Node<'_>, Error> {
    let missing = Error::Edit("the sheet wasn't loaded from this file");
    tree.node(id).filter(|n| n.is_list()).ok_or(missing)
}
