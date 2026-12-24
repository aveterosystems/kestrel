//! Parts that got their footprint from a library in the app.
//!
//! They start from the library's own file and not from the model, as that has settings the model has no place for.
//! Then they change as any part on the board does.

use std::collections::HashMap;

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use super::part::Moved;
use super::place::Layout;
use super::{UNSAVED, Writer};
use crate::board::read_footprint;
use crate::layout::prettify;
use crate::values::first_length;
use crate::{Error, Node, Tree, quote};

/// Files from before this say too much in other ways.
///
/// shortcut: a footprint from a library older than KiCad 7 is written from the model, without what that leaves out,
/// convert its words here once someone has such a library.
const OLDEST: u32 = 20220816;

/// Properties are drawn from here on. Before, only the reference and value were, as texts.
const DRAWN_PROPERTIES: u32 = 20230620;

/// Up to here a margin of zero stood for none.
const ZERO_IS_NONE: u32 = 20240201;

impl Writer<'_> {
    /// `src` is the part's number, and `is_new` says that the file does not have the part yet.
    pub fn started_from_library(&self, part: &Footprint, src: u32, is_new: bool) -> Result<String, Error> {
        let template = part.template.as_ref().ok_or(UNSAVED)?;
        let library = Tree::parse(template.text.as_bytes().to_vec())?;
        let version = library.version();
        if version < OLDEST {
            let mut count = 0;
            return self.fresh_part(part, &mut || {
                count += 1;
                self.names.uuid(&self.uuids.make(src, count - 1))
            });
        }
        let start = self.on_a_board(&library, part, src, is_new)?;
        let start = format!("(kicad_pcb (version {version})\n\t{start}\n)");
        let text = self.changed(&Tree::parse(start.into_bytes())?, part, template)?;
        if is_new { self.rename(text, src, None) } else { Ok(text) }
    }

    /// The library's footprint as it would be at the board's origin.
    fn on_a_board(&self, library: &Tree, part: &Footprint, src: u32, is_new: bool) -> Result<String, Error> {
        let root = library.root();
        let mut tree = library.clone();
        let own = [
            "version",
            "generator",
            "generator_version",
            "tedit",
            "uuid",
            "tstamp",
            "at",
            "path",
            "locked",
            "placed",
            "sheetname",
            "sheetfile",
        ];
        for node in root.args().skip(1) {
            if own.iter().any(|name| node.word() == name.as_bytes()) {
                tree.remove(node.id())?;
            } else if node.head() == b"property" {
                self.settle_property(&mut tree, node, library.version())?;
            }
        }
        if library.version() <= ZERO_IS_NONE && self.names.version > ZERO_IS_NONE {
            let lists = std::iter::once(root).chain(root.all("pad"));
            for margin in lists.flat_map(Node::args).filter(|n| is_zero_margin(*n)) {
                tree.remove(margin.id())?;
            }
        }
        tree.replace(root.arg(0).ok_or(UNSAVED)?.id(), &quote(&part.library))?;
        let mut text = String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| UNSAVED)?;
        if !is_new {
            text = self.rename(text, src, None)?;
        }
        // Its own name is the one it had, and a new one is named with everything in it.
        let name = if part.uuid.is_empty() {
            self.uuids.make(src, 0)
        } else {
            part.uuid.to_string()
        };
        let mut tree = Tree::parse(text.into_bytes())?;
        let layer = tree.root().get("layer").ok_or(UNSAVED)?.id();
        tree.insert(0, Some(layer), &self.names.uuid(&name))?;
        tree.insert(0, Some(layer), "(at 0 0)")?;
        let text = String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| UNSAVED)?;
        let layout = Layout::of(self.tree);
        Ok(if layout.tabs {
            prettify(&text, 1).replace('\n', layout.newline)
        } else {
            text
        })
    }

    /// Lets a property of the library mean the same in a board file of another version.
    fn settle_property(&self, tree: &mut Tree, node: Node, version: u32) -> Result<(), Error> {
        let name = node.arg(0).ok_or(UNSAVED)?;
        let text = match &*name.text() {
            "Reference" => "reference",
            "Value" => "value",
            // One without a place would be shown at the middle of the part.
            _ if version < DRAWN_PROPERTIES && self.names.version >= DRAWN_PROPERTIES => {
                return tree.insert(node.id(), None, "(hide yes)");
            }
            _ => return Ok(()),
        };
        if self.names.version < DRAWN_PROPERTIES && node.get("layer").is_some() {
            tree.replace(name.id(), text)?;
            tree.replace(node.children().next().ok_or(UNSAVED)?.id(), "fp_text")?;
        }
        Ok(())
    }

    /// The part as it is on the board, made from the footprint in `tree`.
    fn changed(&self, tree: &Tree, part: &Footprint, template: &Template) -> Result<String, Error> {
        let node = tree.root().get("footprint").ok_or(UNSAVED)?;
        let mut from = read_footprint(node, tree.version(), &self.new.layers).ok_or(UNSAVED)?;
        let mut fragment = Fragment::of(tree, node)?;
        let (own, others) = self.own_properties(&mut from, part);
        for property in &others {
            let place = from.properties.iter().position(|p| p.name == property.name);
            if let Some(old) = place
                .map(|n| from.properties.remove(n))
                .and_then(|p| place_of(node, &p.name))
            {
                fragment.remove(old)?;
            }
        }
        from.properties.retain(|p| own.iter().any(|o| o.name == p.name));
        let new = Footprint {
            properties: own,
            ..part.clone()
        };
        from.uuid = new.uuid.clone();
        let board = Board {
            layers: self.new.layers.clone(),
            ..Board::default()
        };
        let writer = Writer {
            tree,
            old: &board,
            places: places(&new, &from)?,
            ..*self
        };
        writer.part(&mut fragment, node, &from, &new)?;
        self.pin_types(&mut fragment, node, &from, template)?;
        for property in &others {
            self.other_property(&mut fragment, node, property, part)?;
        }
        fragment.finish()
    }

    /// The fields that are still the library's own, in its order, and all others.
    fn own_properties(&self, from: &mut Footprint, part: &Footprint) -> (Vec<Property>, Vec<Property>) {
        let place = |p: &Property| {
            let place = from.properties.iter().position(|f| f.name == p.name)?;
            let is_drawn = from.properties[place].text.is_some();
            let is_kept = p.text.as_ref().is_some_and(|t| self.new.origin(t.src).is_some());
            (is_drawn == p.text.is_some() && !is_kept).then_some(place)
        };
        let (mut own, others): (Vec<_>, Vec<_>) = part.properties.iter().cloned().partition(|p| place(p).is_some());
        own.sort_by_key(|p| place(p));
        (own, others)
    }

    /// Adds a field that the part had before, or that the schematic gave it.
    fn other_property(&self, f: &mut Fragment, node: Node, p: &Property, part: &Footprint) -> Result<(), Error> {
        let after = [
            "layer",
            "uuid",
            "tstamp",
            "at",
            "descr",
            "tags",
            "property",
            "fp_text",
            "path",
            "sheetname",
        ];
        if let word @ ("Sheetname" | "Sheetfile") = &*p.name {
            return f.word(node, &word.to_lowercase(), &after, Some(&p.value));
        }
        let origin = p.text.as_ref().and_then(|t| Some((t, self.new.origin(t.src)?)));
        let Some((new, origin)) = origin else {
            return f.insert(node, &after[..7], &self.fresh_property(p, part));
        };
        let old = self.old.footprints.iter().flat_map(|f| &f.properties);
        let old = old.filter_map(|p| p.text.as_ref()).find(|t| t.src == Some(origin));
        let kept = self.node(origin)?;
        let mut own = Fragment::of(self.tree, kept)?;
        let place = Moved {
            motion: Motion::NONE,
            place: part.place,
        };
        self.text(&mut own, kept, old.ok_or(UNSAVED)?, new, Some(&place))?;
        f.insert(node, &after[..7], &own.finish()?)
    }

    fn pin_types(&self, f: &mut Fragment, node: Node, from: &Footprint, template: &Template) -> Result<(), Error> {
        for (pad, kind) in from
            .pads
            .iter()
            .zip(&template.pin_types)
            .filter(|(_, kind)| !kind.is_empty())
        {
            let pad = node.args().find(|n| Some(n.id()) == pad.src).ok_or(UNSAVED)?;
            f.word(
                pad,
                "pintype",
                &["net", "layers", "roundrect_rratio", "chamfer"],
                Some(kind),
            )?;
        }
        Ok(())
    }
}

fn is_zero_margin(node: Node) -> bool {
    let is_margin = matches!(
        node.head(),
        b"clearance" | b"solder_mask_margin" | b"solder_paste_margin" | b"solder_paste_margin_ratio"
    );
    is_margin && first_length(node) == Some(0)
}

/// Where a part has the property, which may be a text of its own.
fn place_of<'a>(part: Node<'a>, name: &str) -> Option<Node<'a>> {
    let named = |n: &Node, name: &str| n.arg(0).is_some_and(|word| word.text() == name);
    let text = part.all("fp_text").find(|n| named(n, &name.to_lowercase()));
    part.all("property").find(|n| named(n, name)).or(text)
}

/// Where the insides of the part are in the footprint it was made from, by their numbers.
fn places(part: &Footprint, from: &Footprint) -> Result<HashMap<u32, u32>, Error> {
    fn numbers(f: &Footprint) -> Vec<Source> {
        let texts = f.properties.iter().filter_map(|p| p.text.as_ref()).chain(&f.texts);
        let texts = texts.map(|t| t.src);
        let shapes = f.shapes.iter().map(|s| s.src);
        let zones = f.zones.iter().map(|z| z.src);
        texts
            .chain(shapes)
            .chain(f.pads.iter().map(|p| p.src))
            .chain(zones)
            .collect()
    }
    let (own, places) = (numbers(part), numbers(from));
    if own.len() != places.len() {
        return Err(UNSAVED);
    }
    own.into_iter()
        .zip(places)
        .map(|(own, place)| own.zip(place).ok_or(UNSAVED))
        .collect()
}
