//! The layer table: which layers the board has, and what each name in the file means.

use std::collections::HashMap;
use std::iter;
use std::sync::Arc;

use ecad_model::{CopperUse, Layer, LayerId, LayerKind, LayerSet, Side};

use crate::Node;
use crate::notes::{NoteKind, Notes};
use crate::values::{shared_text, unquoted};

/// From this version on copper layers have fixed names. Before, the only name was the user's.
const FIXED_NAMES: u32 = 20200922;

/// How many layers a [`LayerSet`] has room for.
const MOST_LAYERS: usize = 128;

pub(super) struct LayerTable {
    /// Copper first and from the top down.
    pub list: Vec<Layer>,
    named: HashMap<Vec<u8>, LayerSet>,
}

/// A line of the table in the file.
struct Line<'a> {
    name: Arc<str>,
    usage: &'a [u8],
    /// The user's own name for it.
    title: Option<Arc<str>>,
}

impl LayerTable {
    pub fn read<'a>(node: Option<Node<'a>>, version: u32, notes: &mut Notes<'a>) -> Self {
        let (copper, others) = read_lines(node, notes);
        let mut table = Self {
            list: Vec::new(),
            named: HashMap::new(),
        };
        let last_copper = copper.len() - 1;
        for (n, line) in copper.into_iter().chain(others).enumerate().take(MOST_LAYERS) {
            table.add(LayerId(n as u8), line, last_copper, version);
        }
        table.add_wildcards();
        table
    }

    /// The table of a board that is read already, for reading something else as if it were on it.
    pub fn of(layers: &[Layer]) -> Self {
        let list = layers[..layers.len().min(MOST_LAYERS)].to_vec();
        let mut table = Self {
            named: HashMap::new(),
            list,
        };
        for id in table.ids() {
            let name = table.layer(id).name.as_bytes().to_vec();
            table.named.insert(name, iter::once(id).collect());
        }
        table.add_wildcards();
        table
    }

    fn add(&mut self, id: LayerId, line: Line, last_copper: usize, version: u32) {
        let written = line.name;
        let name: Arc<str> = match id.0 as usize {
            n if version >= FIXED_NAMES || n > last_copper => written.clone(),
            0 => "F.Cu".into(),
            n if n == last_copper => "B.Cu".into(),
            n => format!("In{n}.Cu").into(),
        };
        let (kind, side) = layer_kind(&name, line.usage);
        let only: LayerSet = iter::once(id).collect();
        self.named.insert(written.as_bytes().to_vec(), only);
        self.named.insert(name.as_bytes().to_vec(), only);
        let title = if version < FIXED_NAMES {
            Some(written)
        } else {
            line.title
        };
        self.list.push(Layer {
            title: title.filter(|title| *title != name),
            name,
            kind,
            side,
        });
    }

    /// The names that stand for several layers.
    fn add_wildcards(&mut self) {
        for ending in ["Cu", "Mask", "Paste", "SilkS", "Adhes", "Fab", "CrtYd"] {
            self.add_wildcard(&format!("*.{ending}"), |name| {
                name.split_once('.').is_some_and(|(_, kind)| kind == ending)
            });
        }
        self.add_wildcard("*In.Cu", |name| name.starts_with("In") && name.ends_with(".Cu"));
        self.add_wildcard("F&B.Cu", |name| matches!(name, "F.Cu" | "B.Cu"));
    }

    fn add_wildcard(&mut self, wildcard: &str, covers: impl Fn(&str) -> bool) {
        let covered = self.ids().filter(|&id| covers(&self.layer(id).name)).collect();
        self.named.insert(wildcard.as_bytes().to_vec(), covered);
    }

    fn ids(&self) -> impl Iterator<Item = LayerId> + use<> {
        (0..self.list.len() as u8).map(LayerId)
    }

    fn layer(&self, id: LayerId) -> &Layer {
        &self.list[id.0 as usize]
    }

    /// Every layer a list names. Layers the board does not use are left out.
    pub fn all_in(&self, node: Node) -> LayerSet {
        let sets = node.args().filter_map(|name| self.named.get(unquoted(name.raw())));
        LayerSet(sets.fold(0, |all, set| all | set.0))
    }

    /// The layers a part of a padstack is about: what is over an outer copper layer goes with it.
    pub fn in_padstack(&self, node: Node) -> LayerSet {
        if node.arg(0).is_some_and(|name| unquoted(name.raw()) == b"Inner") {
            // shortcut: a pad copied in the footprint editor loses its look on inner layers, as a footprint is read
            // for two layers. Upgrade when the editor shows those looks.
            return self.named.get(b"*In.Cu".as_slice()).copied().unwrap_or_default();
        }
        let Some(copper) = self.only_in(node) else {
            return LayerSet::default();
        };
        let side = self.layer(copper).side;
        let goes_with = |id: &LayerId| *id == copper || side != Side::Inner && self.layer(*id).side == side;
        self.ids().filter(goes_with).collect()
    }

    /// The layer with this name, if the board has it.
    pub fn named(&self, name: Node) -> Option<LayerId> {
        self.named.get(unquoted(name.raw()))?.iter().next()
    }

    /// The layer a list such as `(layer "F.Cu")` names, if the board has it.
    pub fn only_in(&self, node: Node) -> Option<LayerId> {
        self.named(node.arg(0)?)
    }

    /// The layer of an item. Without one that the board has, the item cannot be shown.
    pub fn of_item<'a>(&self, node: Option<Node<'a>>, item: Node<'a>, notes: &mut Notes<'a>) -> Option<LayerId> {
        let layer = node.and_then(|n| self.only_in(n));
        if layer.is_none() {
            notes.add(NoteKind::LeftOut, b"an item on a layer the board does not use", item);
        }
        layer
    }

    /// The layer of a drawn item, and the mask layer it opens as well, if any.
    pub fn drawn_and_mask(&self, node: Node) -> (Option<LayerId>, Option<LayerId>) {
        let set = self.all_in(node);
        let is_mask = |id: &LayerId| self.layer(*id).kind == LayerKind::Mask;
        let drawn = set.iter().find(|id| !is_mask(id)).or_else(|| set.iter().next());
        (drawn, set.iter().find(|id| is_mask(id) && Some(*id) != drawn))
    }

    pub fn is_copper(&self, id: LayerId) -> bool {
        matches!(self.layer(id).kind, LayerKind::Copper(_))
    }

    pub fn is_edge(&self, id: LayerId) -> bool {
        self.layer(id).kind == LayerKind::Edge
    }

    pub fn is_bottom(&self, id: LayerId) -> bool {
        self.layer(id).side == Side::Bottom
    }

    pub fn copper(&self) -> LayerSet {
        self.ids().filter(|&id| self.is_copper(id)).collect()
    }

    /// The first and the last copper layer.
    pub fn outer_copper(&self) -> (LayerId, LayerId) {
        (LayerId(0), self.copper().iter().last().unwrap_or(LayerId(0)))
    }
}

/// The lines for copper and those for the rest. A board without copper gets KiCad's usual two layers.
fn read_lines<'a>(table: Option<Node<'a>>, notes: &mut Notes<'a>) -> (Vec<Line<'a>>, Vec<Line<'a>>) {
    let (mut copper, mut others) = (Vec::new(), Vec::new());
    for line in table.into_iter().flat_map(Node::args) {
        // The number in front has changed between versions, so only the name and the order count.
        let (Some(name), Some(usage)) = (line.args().next(), line.arg(1)) else {
            notes.problem("a layer without a name", line);
            continue;
        };
        let title = line.args().skip(2).find(|title| title.raw().starts_with(b"\""));
        let is_copper = matches!(usage.raw(), b"signal" | b"power" | b"mixed" | b"jumper");
        let list = if is_copper { &mut copper } else { &mut others };
        list.push(Line {
            name: shared_text(name),
            usage: usage.raw(),
            title: title.map(shared_text),
        });
    }
    if copper.is_empty() {
        copper = usual_lines("F.Cu B.Cu");
        if others.is_empty() {
            others = usual_lines(
                "F.Adhes B.Adhes F.Paste B.Paste F.SilkS B.SilkS F.Mask B.Mask Dwgs.User Cmts.User \
                 Eco1.User Eco2.User Edge.Cuts Margin F.CrtYd B.CrtYd F.Fab B.Fab",
            );
        }
    }
    (copper, others)
}

fn usual_lines(names: &str) -> Vec<Line<'static>> {
    let line = |name: &str| Line {
        name: name.into(),
        usage: b"",
        title: None,
    };
    names.split(' ').map(line).collect()
}

fn layer_kind(name: &str, usage: &[u8]) -> (LayerKind, Side) {
    let (side, kind) = name.split_once('.').unwrap_or(("", name));
    let side = match side {
        "F" => Side::Top,
        "B" => Side::Bottom,
        // The user can say of the other layers where they belong.
        _ => match usage {
            b"front" => Side::Top,
            b"back" => Side::Bottom,
            _ => Side::Inner,
        },
    };
    let kind = match kind {
        "Cu" => LayerKind::Copper(match usage {
            b"power" => CopperUse::Power,
            b"mixed" => CopperUse::Mixed,
            b"jumper" => CopperUse::Jumper,
            _ => CopperUse::Signal,
        }),
        "SilkS" => LayerKind::Silk,
        "Mask" => LayerKind::Mask,
        "Paste" => LayerKind::Paste,
        "Adhes" => LayerKind::Adhesive,
        "CrtYd" => LayerKind::Courtyard,
        "Fab" => LayerKind::Fab,
        "Cuts" => LayerKind::Edge,
        "Margin" => LayerKind::Margin,
        _ => LayerKind::User,
    };
    (kind, side)
}
