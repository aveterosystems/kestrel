//! What layers, nets and settings are called in the file, which has changed over the years.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use super::fragment::Fragment;
use crate::values::new_overbars;
use crate::{Error, Node, Tree, quote};

pub(super) struct Names<'a> {
    pub version: u32,
    board: &'a Board,
    /// The number of each net, in files that number them.
    numbers: Option<Numbers>,
}

struct Numbers {
    of: HashMap<Arc<str>, i64>,
    next: i64,
}

impl<'a> Names<'a> {
    pub fn new(tree: &Tree, board: &'a Board) -> Self {
        let version = tree.version();
        let mut of: HashMap<Arc<str>, i64> = HashMap::from([("".into(), 0)]);
        for net in tree.root().all("net") {
            if let (Some(number), Some(name)) = (net.arg(0).and_then(Node::integer), net.arg(1)) {
                let name = name.text();
                let name = if version < 20210606 {
                    new_overbars(&name).into()
                } else {
                    name.into()
                };
                of.entry(name).or_insert(number);
            }
        }
        // KiCad 10 stopped numbering them.
        let numbered = version < 20251028 || of.len() > 1;
        let next = of.values().max().map_or(1, |n| n + 1);
        Self {
            version,
            board,
            numbers: numbered.then_some(Numbers { of, next }),
        }
    }

    /// The lines that add the nets from `first` on to the table, if the file has one. Nets that nothing is on stay
    /// out: a program may know them from the schematic alone.
    pub fn new_nets(&self, first: usize, used: &HashSet<NetId>) -> Vec<String> {
        let Some(numbers) = &self.numbers else {
            return Vec::new();
        };
        let new = (0..)
            .map(NetId)
            .zip(self.board.nets.iter())
            .skip(first)
            .filter(|(_, net)| !numbers.of.contains_key(&net.name));
        let mut lines: Vec<String> = (numbers.next..)
            .zip(new)
            .filter(|(_, (id, _))| used.contains(id))
            .map(|(n, (_, net))| format!("(net {n} {})", quote(&net.name)))
            .collect();
        // Before the first net comes the one that stands for none.
        if !lines.is_empty() && numbers.next == 1 {
            lines.insert(0, "(net 0 \"\")".to_owned());
        }
        lines
    }

    pub fn layer(&self, layer: LayerId) -> &'a str {
        let l = &self.board.layers[layer.0 as usize];
        match &l.title {
            // Before KiCad 6 the only name a copper layer had was the user's.
            Some(title) if self.version < 20200922 => title,
            _ => &l.name,
        }
    }

    /// Layers as a list. `all` lets a pad on all copper say so with one word.
    pub fn layers(&self, layers: LayerSet, all: bool) -> String {
        let copper: LayerSet = self.board.copper().collect();
        let whole = all && layers.0 & copper.0 == copper.0;
        let rest = LayerSet(if whole { layers.0 & !copper.0 } else { layers.0 });
        let first = whole.then(|| quote("*.Cu"));
        // KiCad has the mask before everything else but copper.
        let is_mask = |l: &LayerId| self.board.layers[l.0 as usize].kind == LayerKind::Mask;
        let copper = rest.iter().filter(|&l| copper.contains(l));
        let others = || rest.iter().filter(|&l| !self.board.copper().any(|c| c == l));
        let order = copper
            .chain(others().filter(is_mask))
            .chain(others().filter(|l| !is_mask(l)));
        let names: Vec<String> = first.into_iter().chain(order.map(|l| quote(self.layer(l)))).collect();
        let word = if names.len() == 1 && !all { "layer" } else { "layers" };
        format!("({word} {})", names.join(" "))
    }

    pub fn has_numbers(&self) -> bool {
        self.numbers.is_some()
    }

    /// The opposite of a layer or a wildcard, by its name in the file.
    fn opposite(&self, name: &str) -> String {
        let named = (0..self.board.layers.len() as u8)
            .map(LayerId)
            .find(|&l| self.layer(l) == name || *self.board.layers[l.0 as usize].name == *name);
        match (named, name.split_once('.')) {
            (Some(layer), _) => self.layer(self.board.opposite(layer)).to_owned(),
            // The board does not use this one, but it still has a side.
            (None, Some(("F", kind))) => format!("B.{kind}"),
            (None, Some(("B", kind))) => format!("F.{kind}"),
            (None, _) => name.to_owned(),
        }
    }

    /// Names the opposite layers in a `layer` or `layers` list.
    pub fn turn_over(&self, fragment: &mut Fragment, layers: Node) -> Result<(), Error> {
        for l in layers.args().filter(|l| !l.is_list() && l.raw() != b"knockout") {
            let (name, other) = (l.text(), self.opposite(&l.text()));
            if name != other {
                fragment.replace(l, &alike(l, &other))?;
            }
        }
        Ok(())
    }

    /// Puts an item on another layer. One that opens the mask as well opens it on that side then.
    pub fn relayer(&self, fragment: &mut Fragment, node: Node, old: LayerId, new: LayerId) -> Result<(), Error> {
        if old == new {
            return Ok(());
        }
        if let Some(l) = node.get("layer").and_then(|l| l.arg(0)) {
            return fragment.replace(l, &alike(l, self.layer(new)));
        }
        let layers = node.get("layers").ok_or(super::UNSAVED)?;
        if new == self.board.opposite(old) {
            self.turn_over(fragment, layers)
        } else {
            fragment.replace(layers, &format!("(layer {})", quote(self.layer(new))))
        }
    }

    /// A net as the list of an item. Pads give its name in every version.
    pub fn net(&self, net: NetId, is_pad: bool) -> String {
        let name = &self.board.nets[net.0 as usize].name;
        match self.net_number(net) {
            Some(n) if is_pad => format!("(net {n} {})", quote(name)),
            Some(n) => format!("(net {n})"),
            None => format!("(net {})", quote(name)),
        }
    }

    fn net_number(&self, net: NetId) -> Option<i64> {
        let numbers = self.numbers.as_ref()?;
        let name = &self.board.nets[net.0 as usize].name;
        // A net the file does not have yet gets its number from its place among the new ones.
        let new = || {
            let nets = &self.board.nets[..net.0 as usize];
            nets.iter().filter(|n| !numbers.of.contains_key(&n.name)).count() as i64
        };
        Some(numbers.of.get(name).copied().unwrap_or_else(|| numbers.next + new()))
    }

    /// Changes the net of an item. Tracks and vias say so when they have none, and the rest say nothing.
    pub fn set_net(&self, fragment: &mut Fragment, node: Node, net: NetId) -> Result<(), Error> {
        let name = &self.board.nets[net.0 as usize].name;
        let is_track = matches!(node.head(), b"segment" | b"arc" | b"via");
        if let Some(old) = node.get("net_name").and_then(|n| n.arg(0)) {
            fragment.replace(old, &alike(old, name))?;
        }
        match node.get("net") {
            Some(old) if net == NetId::NONE && !is_track && self.numbers.is_none() => fragment.remove(old),
            Some(old) => {
                let new = Tree::parse(self.net(net, old.arg(1).is_some()).into_bytes())?;
                for (old, new) in old.args().zip(new.root().args()) {
                    fragment.replace(old, &String::from_utf8_lossy(new.raw()))?;
                }
                Ok(())
            }
            None if net == NetId::NONE => Ok(()),
            None => {
                let after = ["layer", "layers", "solder_mask_margin", "chamfer", "roundrect_rratio"];
                fragment.insert(node, &after, &self.net(net, node.head() == b"pad"))
            }
        }
    }

    /// Whether settings are lists such as `(locked yes)` and not single words.
    fn has_lists(&self) -> bool {
        self.version >= 20230924
    }

    /// How a via says that it keeps its net, which older versions take without a value only.
    pub fn free(&self) -> &'static str {
        if self.has_lists() { "(free yes)" } else { "(free)" }
    }

    pub fn flag_text(&self, name: &str) -> String {
        if self.has_lists() {
            format!("({name} yes)")
        } else {
            name.to_owned()
        }
    }

    /// Turns a setting that is usually off on or off.
    pub fn flag(&self, fragment: &mut Fragment, node: Node, name: &str, on: bool) -> Result<(), Error> {
        for old in node.args().filter(|n| n.word() == name.as_bytes()) {
            fragment.remove(old)?;
        }
        // KiCad has no way to say that a target is locked, and opens no board that does.
        if !on || node.head() == b"target" {
            return Ok(());
        }
        // Where KiCad has it: after the sizes of copper and before the layer of the rest.
        let after = match node.head() {
            b"footprint" | b"module" | b"gr_text" | b"fp_text" | b"property" => &[][..],
            b"gr_text_box" | b"fp_text_box" => &[],
            // KiCad opens no board with a dimension that starts with anything but its type.
            b"dimension" => &["type"],
            // Nor one whose generated tracks start with anything but their name.
            b"generated" => &["uuid", "id"],
            b"segment" | b"arc" => &["width"],
            b"via" => &["layers", "remove_unused_layers", "keep_end_layers", "start_end_only"],
            b"zone" => &["net", "net_name"],
            b"table" => &["uuid"],
            _ => &["stroke", "width", "fill"],
        };
        // Some kinds only take the list, even in the files that have words elsewhere.
        if matches!(node.head(), b"property" | b"image") {
            return fragment.insert(node, after, &format!("({name} yes)"));
        }
        // Before a text's own words, or it would be taken for one of them.
        if !self.has_lists() && !matches!(node.head(), b"footprint" | b"module") {
            // A text of a part starts with what it is for.
            let first = if node.head() == b"fp_text" { 1 } else { 0 };
            return fragment.insert_after(node, node.children().nth(first), name);
        }
        fragment.insert(node, after, &self.flag_text(name))
    }

    /// The list that names an item.
    pub fn uuid(&self, uuid: &str) -> String {
        if self.has_quoted_uuids() {
            format!("(uuid \"{uuid}\")")
        } else {
            format!("(tstamp {uuid})")
        }
    }

    pub fn has_quoted_uuids(&self) -> bool {
        self.version >= 20231231
    }
}

/// A name with quotes, unless the file has it without and it can do without.
pub(super) fn alike(old: Node, new: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '/' | '*' | '&');
    if old.raw().starts_with(b"\"") || new.is_empty() || !new.chars().all(plain) {
        quote(new)
    } else {
        new.to_owned()
    }
}
