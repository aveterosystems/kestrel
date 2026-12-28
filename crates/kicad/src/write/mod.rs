//! From an edited board back to its file, changing as little of it as possible.
//!
//! An item that was edited keeps its text, and only the numbers and words that changed are replaced. A copy
//! starts from the text of what it is a copy of, so it has all of it, also what the model has no place for.
//! Everything else new is written as KiCad 10 does.
//!
//! In reading order: `mod` compares the two boards, `thing` sorts what is on them by its place in the file,
//! `fragment` changes the text of one item, `names` knows what layers and nets are called in the file,
//! `motion` finds how something was moved, `points` writes outlines and `pour` how zones are filled. `copper`,
//! `zone`, `shape`, `text`, `part` and `pad` change items of their kind, `padstack` what a pad or via is on other
//! layers, `machining` what is drilled out of it again, `teardrops` what a pad or via asks of its teardrops, and `carried` moves the ones the model has only as lines
//! and texts. `fresh` and `fresh_part` write new items, `template` writes parts from their library's file, `place`
//! puts them in, `stackup` changes what the board is made of, `origins` where the grid and the files for making it start, `page` the size of its page and the title block, `uuid` names them, `groups` says who is with whom,
//! `marks` reads what the model keeps by number, `accepted` names what accepted findings are about, and `variants` writes how parts differ in each design variant.
//! `new_project` makes the files of an empty one, and `relayer` gives a board more or fewer copper layers.
//! `footprint` writes a footprint's own file in the same way, as a board that holds only that part.

mod accepted;
mod carried;
mod copper;
mod dimension;
mod footprint;
mod fragment;
mod fresh;
mod fresh_part;
mod groups;
mod machining;
mod marks;
mod motion;
mod names;
mod new_project;
mod origins;
mod pad;
mod padstack;
mod page;
mod part;
mod place;
mod points;
mod pour;
mod relayer;
mod schematic;
mod shape;
mod stackup;
mod teardrops;
mod template;
mod text;
mod thing;
mod uuid;
mod variants;
mod zone;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use ecad_model::*;

use crate::{Error, LoadedBoard, Node, Tree};
use fragment::Fragment;
use groups::Named;
use names::Names;
use part::Moved;
use thing::{Thing, Things};
use uuid::Uuids;

pub use accepted::name_exclusions;
pub use footprint::{new_footprint, write_footprint};
pub(crate) use marks::read_marks;
pub use new_project::new_project;
pub(crate) use new_project::settings as project_settings;
pub use relayer::relayer;
pub use schematic::{
    library_symbol_text, name_sheet_exclusions, new_sheet_path, new_symbol_library, write_library_symbol,
    write_schematic,
};
pub(crate) use uuid::uuid_number;

/// An edit of something the model holds, but that no command makes yet.
const UNSAVED: Error = Error::Edit("this kind of change can't be saved yet");

/// The file of a board with the edits that lead from what was loaded to `edited`.
///
/// It always starts from the file as it was loaded, so it can be called after every edit, and gives the
/// same text for the same board. A board without edits gives the file byte for byte. The tree is for
/// [`crate::save`]. The `src` numbers of `edited` go on belonging to the loaded file and not to this one.
pub fn write_board(loaded: &LoadedBoard, edited: &Board) -> Result<Tree, Error> {
    let writer = Writer {
        tree: &loaded.tree,
        old: &loaded.board,
        new: edited,
        names: &Names::new(&loaded.tree, edited),
        uuids: Uuids::of(&loaded.tree),
        places: HashMap::new(),
        in_library: false,
    };
    writer.check_settings()?;
    writer.write()
}

/// What every part of the work needs to know.
struct Writer<'a> {
    tree: &'a Tree,
    old: &'a Board,
    new: &'a Board,
    names: &'a Names<'a>,
    uuids: Uuids,
    /// Where in the tree things are that were made from it but have numbers of their own.
    places: HashMap<u32, u32>,
    /// Writing a footprint's own file, where pads, drawings and texts may come and go inside the part.
    in_library: bool,
}

impl<'a> Writer<'a> {
    /// Refuses to leave out a change without a word.
    fn check_settings(&self) -> Result<(), Error> {
        let (old, new) = (self.old, self.new);
        let same = old.layers.len() == new.layers.len()
            && (&old.finish, old.special) == (&new.finish, new.special)
            // The other limits are in the project's file, as are the classes that nets are in.
            && old.limits.with(&new.limits) == *new.limits
            && old.cover == new.cover
            && old.variables == new.variables
            && old.nets.len() <= new.nets.len()
            && old.nets.iter().zip(&*new.nets).all(|(old, new)| old.name == new.name);
        if same { Ok(()) } else { Err(UNSAVED) }
    }

    fn write(&self) -> Result<Tree, Error> {
        let mut tree = self.tree.clone();
        self.stack(&mut tree)?;
        self.variant_list(&mut tree)?;
        self.origins(&mut tree)?;
        page::change(self.tree, &mut tree, &self.old.title, &self.new.title)?;
        let (before, after) = (Things::on(self.old), Things::on(self.new));
        let grouped = self.newly_grouped();
        let is_nameless = |src: u32, node: Node| grouped.contains(&src) && groups::name(node).is_none();
        // KiCad gives some things no name, such as teardrops, but a group lists what is in it by name.
        let name_if_grouped = |fragment: &mut Fragment, src: u32, node: Node| {
            if !is_nameless(src, node) {
                return Ok(());
            }
            let name = self.names.uuid(&self.uuids.make(src, 0));
            fragment.insert(node, &["layer", "layers"], &name)
        };
        for &src in &before.order {
            let node = self.node(src)?;
            let after = after.by_src.get(&src);
            if let Some(part) = after.and_then(Thing::with_template) {
                tree.edit(node.span(), self.started_from_library(part, src, false)?)?;
                continue;
            }
            match (&before.by_src[&src], after) {
                (_, None) => tree.remove(src)?,
                (old, Some(new))
                    if old == new
                        && !self.is_relocked(new)
                        && !is_nameless(src, node)
                        && !self.is_revaried(old, new) => {}
                (old, Some(new)) if let Some(text) = self.redrawn_dimension(node, old, new) => {
                    tree.edit(node.span(), place::Layout::of(self.tree).item(&text))?;
                }
                (old, Some(new)) => {
                    let mut fragment = Fragment::of(self.tree, node)?;
                    self.change(&mut fragment, node, old, new, None)?;
                    name_if_grouped(&mut fragment, src, node)?;
                    tree.edit(node.span(), fragment.finish()?)?;
                }
            }
        }
        let nets = self.names.new_nets(self.old.nets.len(), &used_nets(self.new));
        let mut added: Vec<_> = nets.into_iter().map(|line| (place::rank(b"net"), line)).collect();
        let mut new = HashMap::new();
        for &src in after.order.iter().filter(|src| !before.by_src.contains_key(src)) {
            let thing = &after.by_src[&src];
            let known = added.len();
            match (thing.with_template(), self.new.origin(Some(src))) {
                (Some(part), _) => {
                    added.push((place::rank(b"footprint"), self.started_from_library(part, src, true)?));
                }
                (None, Some(origin)) => {
                    let node = self.node(origin)?;
                    let old = before.by_src.get(&origin).ok_or(UNSAVED)?;
                    if let Some(text) = self.redrawn_dimension(node, old, thing) {
                        added.push((place::rank(b"dimension"), self.rename(text, src, None)?));
                        continue;
                    }
                    let mut fragment = Fragment::of(self.tree, node)?;
                    self.change(&mut fragment, node, old, thing, None)?;
                    // A copied area has its name already, also where what it is a copy of has none to put it in.
                    if !groups::has_name(node) && (grouped.contains(&src) || !thing.zones.is_empty()) {
                        fragment.insert(node, &["layer", "layers"], &self.names.uuid(&self.uuids.make(src, 0)))?;
                    }
                    let own = thing.zones.first().map(|zone| uuid::uuid_text(zone.uuid));
                    added.push((place::rank(node.head()), self.rename(fragment.finish()?, src, own)?));
                }
                (None, None) => added.extend(self.fresh(thing, src)?),
            }
            if let Some((_, text)) = added.get(known).filter(|_| grouped.contains(&src)) {
                let text = Tree::parse(text.clone().into_bytes())?;
                new.extend(groups::name(text.root()).map(|name| (src, name)));
            }
        }
        for (n, thing) in (0..).zip(&after.unnumbered) {
            added.extend(self.fresh(thing, u32::MAX - n)?);
        }
        let (before, after) = (&before, &after);
        added.extend(self.regroup(&mut tree, &Named { before, after, new })?);
        self.insert(&mut tree, added)?;
        Ok(tree)
    }

    /// Whether how a part differs in the variants changed.
    fn is_revaried(&self, old: &Thing, new: &Thing) -> bool {
        old.parts
            .iter()
            .zip(&new.parts)
            .any(|(old, new)| self.has_new_variants(old, new))
    }

    /// Whether a text in a part was locked or unlocked, which the part itself does not show.
    fn is_relocked(&self, thing: &Thing) -> bool {
        let (old, new) = (&self.old.locked, &self.new.locked);
        let texts = thing
            .parts
            .iter()
            .flat_map(|f| &f.properties)
            .filter_map(|p| p.text.as_ref()?.src);
        !Arc::ptr_eq(old, new) && texts.into_iter().any(|n| old.contains(&n) != new.contains(&n))
    }

    fn node(&self, id: u32) -> Result<Node<'a>, Error> {
        let missing = Error::Edit("the board wasn't loaded from this file");
        self.tree.node(id).filter(|n| n.is_list()).ok_or(missing)
    }

    /// Changes the text of a thing from what it was to what it is. `moved` says how the part it is in moved.
    fn change(
        &self,
        fragment: &mut Fragment,
        node: Node,
        old: &Thing,
        new: &Thing,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        if old.counts() != new.counts() {
            return Err(UNSAVED);
        }
        if old.locked != new.locked {
            self.names.flag(fragment, node, "locked", new.locked)?;
        }
        match (node.head(), new) {
            (b"segment" | b"arc", new) if new.tracks.len() == 1 => {
                self.track(fragment, node, old.tracks[0], new.tracks[0])
            }
            (b"via", new) if new.vias.len() == 1 => self.via(fragment, node, old.vias[0], new.vias[0]),
            (b"zone", new) if new.zones.len() == 1 => self.zone(fragment, node, old.zones[0], new.zones[0]),
            (b"pad", new) if new.pads.len() == 1 => self.pad(fragment, node, old.pads[0], new.pads[0], moved),
            (b"footprint" | b"module", new) if new.parts.len() == 1 => {
                self.part(fragment, node, old.parts[0], new.parts[0])
            }
            (b"gr_text" | b"fp_text" | b"property", new) if new.texts.len() == 1 => {
                self.text(fragment, node, old.texts[0], new.texts[0], moved)
            }
            (head, new) if shape::is_shape(head) && !new.shapes.is_empty() => {
                self.shape(fragment, node, old.shapes[0], new.shapes[0])
            }
            _ => self.whole(fragment, node, old, new, moved),
        }
    }
}

/// The nets that something on the board is on.
fn used_nets(board: &Board) -> HashSet<NetId> {
    let parts = || board.footprints.iter();
    let copper = board
        .tracks
        .iter()
        .map(|t| t.net)
        .chain(board.vias.iter().map(|v| v.net));
    let areas = board.zones.iter().chain(parts().flat_map(|f| &f.zones)).map(|z| z.net);
    let pads = parts().flat_map(|f| f.pads.iter().map(|p| p.net));
    let shapes = board
        .shapes
        .iter()
        .chain(parts().flat_map(|f| &f.shapes))
        .map(|s| s.net);
    copper.chain(areas).chain(pads).chain(shapes).collect()
}
