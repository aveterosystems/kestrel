//! What pads and vias say about layers where they are different from the front.
//!
//! The words are ported from KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::*;

use super::fragment::Fragment;
use super::pad::numbered_like;
use super::{UNSAVED, Writer};
use crate::{Error, Node, Tree, length, quote};

/// Words about the copper of a pad that a padstack may say again for a layer.
const LOOK: [&[u8]; 7] = [
    b"size",
    b"rect_delta",
    b"roundrect_rratio",
    b"chamfer_ratio",
    b"chamfer",
    b"options",
    b"primitives",
];

impl Writer<'_> {
    /// The sizes of a via as a list, or nothing when it is the same on all layers.
    pub fn via_padstack(&self, v: &Via) -> String {
        let sizes: Vec<_> = v.others.iter().map(|(layers, _)| *layers).collect();
        self.padstack(&sizes, |n| format!("(size {})", length(v.others[n].1)))
    }

    /// The looks of a pad as a list, or nothing when it is the same on all layers. `look` writes one.
    pub fn pad_padstack(
        &self,
        p: &Pad,
        mut look: impl FnMut(&PadLook) -> Result<String, Error>,
    ) -> Result<String, Error> {
        let looks: Vec<String> = p.others.iter().map(&mut look).collect::<Result<_, _>>()?;
        let layers: Vec<_> = p.others.iter().map(|look| look.layers).collect();
        Ok(self.padstack(&layers, |n| looks[n].clone()))
    }

    /// `say` gives what holds for each of the groups of layers.
    fn padstack(&self, groups: &[LayerSet], say: impl Fn(usize) -> String) -> String {
        if groups.is_empty() {
            return String::new();
        }
        let copper: Vec<LayerId> = self.new.copper().collect();
        let back = copper.last().copied().unwrap_or_default();
        let inner: LayerSet = copper
            .iter()
            .copied()
            .filter(|&l| l != LayerId(0) && l != back)
            .collect();
        let is_simple = matches!(groups, [a, b] if *a == inner && b.contains(back));
        let mode = if is_simple { "front_inner_back" } else { "custom" };
        let mut out = format!("(padstack (mode {mode})");
        for (n, group) in groups.iter().enumerate() {
            let names: Vec<&str> = match is_simple && n == 0 {
                true => vec!["Inner"],
                false => copper
                    .iter()
                    .filter(|&&l| group.contains(l))
                    .map(|&l| self.names.layer(l))
                    .collect(),
            };
            for name in names {
                let _ = write!(out, " (layer {} {})", quote(name), say(n));
            }
        }
        out + ")"
    }

    /// Whether two pads look the same on all layers, however they say so.
    pub fn is_same_look(&self, old: &Pad, new: &Pad) -> bool {
        let is_same = |layer| {
            let (old, new) = (old.on(layer), new.on(layer));
            (old.size, old.offset) == (new.size, new.offset) && numbered_like(&old.shape, &new.shape) == new.shape
        };
        old.others == new.others || self.new.copper().all(is_same)
    }

    /// Changes the sizes a via has on other layers than the front.
    pub fn via_sizes(&self, f: &mut Fragment, node: Node, old: &Via, new: &Via) -> Result<(), Error> {
        if old.others == new.others || self.new.copper().all(|l| old.size_on(l) == new.size_on(l)) {
            return Ok(());
        }
        let text = self.via_padstack(new);
        match node.get("padstack") {
            Some(old) if text.is_empty() => f.remove(old),
            Some(old) => f.replace(old, &text),
            None => f.insert(node, &["layers", "locked", "free", "tenting", "filling"], &text),
        }
    }

    /// Gives a pad that is turned over the front it had at its back, and the other way round. Its text is
    /// mirrored already, and the names of its inner layers are changed.
    pub fn swap_front_and_back(&self, pad: String) -> Result<String, Error> {
        let before = Tree::parse(pad.into_bytes())?;
        let root = before.root();
        let copper: Vec<&str> = self.new.copper().map(|l| self.names.layer(l)).collect();
        let (Some(stack), [front, inner @ .., back]) = (root.get("padstack"), &copper[..]) else {
            return text_of(&before);
        };
        let layers: Vec<Node> = stack.all("layer").collect();
        let is = |part: &Node, name: &str| part.arg(0).is_some_and(|word| word.text() == name);
        let Some(at_back) = layers.iter().copied().find(|part| is(part, back)) else {
            return text_of(&before);
        };
        // Some files say it twice, and then the pad itself does not count.
        let at_front = layers.iter().copied().find(|part| is(part, front));
        let (front, other) = (Said::of(at_front.unwrap_or(root)), Said::of(at_back));
        let mut after = before.clone();
        Said::of(root).take_out(&mut after)?;
        at_front.map_or(Ok(()), |part| after.remove(part.id()))?;
        other.take_out(&mut after)?;
        other.put_in_pad(&mut after, root)?;
        front.put_in_layer(&mut after, at_back)?;
        // A layer without a word of its own was like the old front.
        let unnamed = inner
            .iter()
            .filter(|name| !layers.iter().any(|part| is(part, name) || is(part, "Inner")));
        for name in unnamed {
            let list = format!("(layer {} {})", quote(name), front.for_layer()?.join(" "));
            after.insert(stack.id(), None, &list)?;
        }
        text_of(&after)
    }
}

fn text_of(tree: &Tree) -> Result<String, Error> {
    String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| Error::Edit("the item has text that is not Unicode"))
}

/// What is said about the copper of a pad in one place: in the pad itself for the front, or in one of the
/// layers of its padstack.
struct Said<'a> {
    shape: Option<Node<'a>>,
    offset: Option<Node<'a>>,
    words: Vec<Node<'a>>,
}

impl<'a> Said<'a> {
    fn of(list: Node<'a>) -> Self {
        let is_pad = list.head() == b"pad";
        let shape = if is_pad { list.arg(2) } else { list.get("shape") };
        let around = if is_pad { list.get("drill") } else { Some(list) };
        Self {
            shape,
            offset: around.and_then(|n| n.get("offset")),
            words: list.args().filter(|n| LOOK.contains(&n.head())).collect(),
        }
    }

    fn take_out(&self, tree: &mut Tree) -> Result<(), Error> {
        // In the pad itself the shape is a word that must not be missing, so that one is replaced.
        let shape = self.shape.filter(|n| n.is_list());
        let all = self.words.iter().copied().chain(shape).chain(self.offset);
        all.into_iter().try_for_each(|n| tree.remove(n.id()))
    }

    fn shape_name(&self) -> Result<String, Error> {
        let shape = self.shape.ok_or(UNSAVED)?;
        let word = if shape.is_list() { shape.arg(0) } else { Some(shape) };
        Ok(word.ok_or(UNSAVED)?.text().into_owned())
    }

    fn put_in_pad(&self, tree: &mut Tree, pad: Node) -> Result<(), Error> {
        tree.replace(pad.arg(2).ok_or(UNSAVED)?.id(), &self.shape_name()?)?;
        let place = pad.get("at").ok_or(UNSAVED)?.id();
        for word in &self.words {
            tree.insert(pad.id(), Some(place), &written(*word))?;
        }
        let Some(offset) = self.offset.map(written) else {
            return Ok(());
        };
        match pad.get("drill") {
            Some(drill) => {
                let last = drill.children().filter(|n| !n.is_list()).last();
                tree.insert(drill.id(), last.map(Node::id), &offset)
            }
            None => tree.insert(pad.id(), Some(place), &format!("(drill {offset})")),
        }
    }

    fn put_in_layer(&self, tree: &mut Tree, layer: Node) -> Result<(), Error> {
        let name = layer.arg(0).ok_or(UNSAVED)?.id();
        self.for_layer()?
            .iter()
            .try_for_each(|list| tree.insert(layer.id(), Some(name), list))
    }

    /// As the lists that a layer of a padstack has.
    fn for_layer(&self) -> Result<Vec<String>, Error> {
        let shape = format!("(shape {})", self.shape_name()?);
        let rest = self.words.iter().copied().chain(self.offset).map(written);
        Ok(std::iter::once(shape).chain(rest).collect())
    }
}

/// A list as the file has it.
fn written(node: Node) -> String {
    String::from_utf8_lossy(node.source()).into_owned()
}
