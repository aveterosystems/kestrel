//! What the panels and tables show, worked out once when a design is opened.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use ecad_model::{Board, CopperUse, LayerId, LayerKind, NetId, Nm, Point, Rect, Schematic, ShapeKind, StackKind};
use ecad_nets::{Nets, Page};

use crate::design::{
    electrical::{ampacity, foil},
    names::{by_name, footprint_name, length, net_short},
};

#[derive(Clone, Debug, Default)]
pub struct NetFacts {
    pub length: f64,
    pub tracks: usize,
    pub vias: usize,
    pub width: (Nm, Nm),
    /// Length and number of tracks on each copper layer, from the top.
    pub by: Vec<(f64, usize)>,
    /// The part and pad behind each pin, one per pad number.
    pub pins: Vec<(usize, usize)>,
    /// The least any of its tracks can carry for a 10 °C rise.
    pub amps: Option<f64>,
}

/// Parts that share a value and a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct BomLine {
    pub parts: Vec<usize>,
    pub refs: String,
    pub value: String,
    pub footprint: String,
    pub about: String,
}

/// A use of a sheet, as a tree of them is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLine {
    /// A place in [`Schematic::instances`].
    pub at: usize,
    pub deep: usize,
    pub parts: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub copper: Vec<LayerId>,
    /// What each copper layer is for, in a word.
    pub role: Vec<String>,
    pub nets: Vec<NetFacts>,
    /// The nets worth listing, in name order: no loose pins.
    pub net_list: Vec<NetId>,
    /// Footprints that are parts, in reference order.
    pub part_list: Vec<usize>,
    pub bom: Vec<BomLine>,
    /// The symbols of each reference: the use of the sheet, and the symbol's place on it.
    pub symbols: HashMap<Arc<str>, Vec<(usize, u32)>>,
    /// The first part of each reference.
    pub part_of: HashMap<Arc<str>, usize>,
    /// Every use of a sheet under its parent, in page order.
    pub sheet_list: Vec<SheetLine>,
    /// The sheets each net is on.
    pub sheets_of: HashMap<NetId, Vec<usize>>,
    /// The board's name for each net of the schematic, by its number there.
    pub net_of: Vec<NetId>,
    /// Width and height of the outline.
    pub size: Option<(Nm, Nm)>,
}

impl Facts {
    pub fn new(board: &Board, schematic: &Schematic, drawn: &Nets) -> Self {
        // KiCad numbers its copper from the front, the back, then inwards, so the order to show
        // comes from the stack where there is one.
        let mut copper: Vec<LayerId> = board
            .stackup
            .iter()
            .filter_map(|s| {
                if let StackKind::Copper(l) = s.kind {
                    Some(l)
                } else {
                    None
                }
            })
            .collect();
        if copper.is_empty() {
            copper = board.copper().collect();
            copper.sort_by_key(|l| (board.layers[l.0 as usize].side as u8, l.0));
        }

        let mut nets = vec![
            NetFacts {
                by: vec![(0., 0); copper.len()],
                ..Default::default()
            };
            board.nets.len()
        ];
        for t in board.tracks.iter() {
            let Some(n) = nets.get_mut(t.net.0 as usize) else {
                continue;
            };
            let long = length(t);
            let outer = copper.first() == Some(&t.layer) || copper.last() == Some(&t.layer);
            let amps = ampacity(t.width, foil(board, t.layer), outer);
            n.width = if n.tracks == 0 {
                (t.width, t.width)
            } else {
                (n.width.0.min(t.width), n.width.1.max(t.width))
            };
            n.length += long;
            n.tracks += 1;
            n.amps = Some(n.amps.map_or(amps, |a| a.min(amps)));
            if let Some(i) = copper.iter().position(|c| *c == t.layer) {
                n.by[i].0 += long;
                n.by[i].1 += 1;
            }
        }
        for v in board.vias.iter() {
            if let Some(n) = nets.get_mut(v.net.0 as usize) {
                n.vias += 1;
            }
        }
        for (i, f) in board.footprints.iter().enumerate() {
            let mut seen: Vec<(&str, NetId)> = vec![];
            for (k, p) in f.pads.iter().enumerate() {
                if p.net != NetId::NONE && !seen.contains(&(&*p.number, p.net)) {
                    seen.push((&p.number, p.net));
                    if let Some(n) = nets.get_mut(p.net.0 as usize) {
                        n.pins.push((i, k));
                    }
                }
            }
        }

        let short: Vec<String> = board.nets.iter().map(|n| net_short(&n.name)).collect();
        let mut net_list: Vec<NetId> = (1..board.nets.len() as u32)
            .map(NetId)
            .filter(|n| !board.nets[n.0 as usize].name.starts_with("unconnected-"))
            .collect();
        net_list.sort_by(|x, y| by_name(&short[x.0 as usize], &short[y.0 as usize]));

        let mut part_list: Vec<usize> = (0..board.footprints.len())
            .filter(|&i| !board.footprints[i].pads.is_empty() && !board.footprints[i].reference().is_empty())
            .collect();
        part_list.sort_by(|x, y| by_name(board.footprints[*x].reference(), board.footprints[*y].reference()));

        let mut groups: BTreeMap<(&str, &str), Vec<usize>> = BTreeMap::new();
        for &i in part_list.iter().filter(|&&i| !board.footprints[i].flags.not_in_bom) {
            groups
                .entry((board.footprints[i].value(), &board.footprints[i].library))
                .or_default()
                .push(i);
        }
        let mut bom: Vec<BomLine> = groups
            .into_iter()
            .map(|((value, library), parts)| BomLine {
                refs: parts
                    .iter()
                    .map(|i| board.footprints[*i].reference())
                    .collect::<Vec<_>>()
                    .join(" "),
                value: value.to_owned(),
                footprint: footprint_name(library).to_owned(),
                about: board.footprints[parts[0]]
                    .description
                    .as_deref()
                    .unwrap_or("")
                    .to_owned(),
                parts,
            })
            .collect();
        bom.sort_by(|x, y| by_name(&x.refs, &y.refs));

        let mut symbols: HashMap<Arc<str>, Vec<(usize, u32)>> = HashMap::new();
        for page in (0..schematic.instances.len()).filter_map(|i| Page::new(schematic, i)) {
            for (i, y) in (0..).zip(page.sheet().symbols.iter()) {
                let name = page.reference(y);
                // Power symbols and the like are not parts.
                if !name.starts_with('#') {
                    symbols.entry(name.into()).or_default().push((page.instance, i));
                }
            }
        }
        let mut parts = vec![0; schematic.instances.len()];
        for uses in symbols.values() {
            let mut on: Vec<usize> = uses.iter().map(|u| u.0).collect();
            on.dedup();
            on.into_iter().for_each(|i| parts[i] += 1);
        }
        let mut below: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        for (i, p) in schematic.instances.iter().enumerate() {
            below.entry(p.parent).or_default().push(i);
        }
        let mut sheet_list = vec![];
        let mut todo = vec![(None, 0)];
        while let Some((at, deep)) = todo.pop() {
            if let Some(at) = at {
                sheet_list.push(SheetLine {
                    at,
                    deep: deep - 1,
                    parts: parts[at],
                });
            }
            let mut next = below.remove(&at).unwrap_or_default();
            next.sort_by(|a, b| by_name(&schematic.instances[*a].page, &schematic.instances[*b].page));
            todo.extend(next.into_iter().rev().map(|i| (Some(i), deep + 1)));
        }
        let mut part_of = HashMap::new();
        for (i, f) in board.footprints.iter().enumerate() {
            part_of.entry(f.reference().into()).or_insert(i);
        }
        let by_name: HashMap<&str, NetId> = (1..)
            .map(NetId)
            .zip(board.nets.iter().skip(1))
            .map(|(i, n)| (&*n.name, i))
            .collect();
        let net_of: Vec<NetId> = drawn
            .all()
            .map(|n| by_name.get(drawn.name(n)).copied().unwrap_or(NetId::NONE))
            .collect();
        let mut sheets_of = HashMap::new();
        for (n, &net) in drawn.all().zip(&net_of).filter(|(_, net)| **net != NetId::NONE) {
            let mut on: Vec<usize> = drawn.items(n).iter().map(|i| i.0 as usize).collect();
            on.sort_unstable();
            on.dedup();
            sheets_of.insert(net, on);
        }

        let mut edge = Rect::EMPTY;
        for x in board.shapes.iter() {
            let on = board
                .layers
                .get(x.layer.0 as usize)
                .is_some_and(|l| l.kind == LayerKind::Edge);
            if on {
                corners(&x.kind).into_iter().for_each(|p| edge.add(p));
            }
        }
        let size = (!edge.is_empty()).then(|| (edge.max.x - edge.min.x, edge.max.y - edge.min.y));
        let role = roles(board, &copper);
        Self {
            copper,
            role,
            nets,
            net_list,
            part_list,
            bom,
            symbols,
            part_of,
            sheet_list,
            sheets_of,
            net_of,
            size,
        }
    }
}

fn corners(k: &ShapeKind) -> Vec<Point> {
    match k {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(a) => a.flatten(10_000),
        ShapeKind::Circle { centre: c, radius: r } => {
            vec![Point::new(c.x - r, c.y - r), Point::new(c.x + r, c.y + r)]
        }
        ShapeKind::Rect { a, b, .. } => vec![*a, *b],
        ShapeKind::Polygon(p) => p.concat(),
        ShapeKind::Bezier(p) => p.to_vec(),
    }
}

/// The outer layers are named for where they are, and the inner ones for what they carry: the
/// user's own title, else ground or power by the areas poured there.
fn roles(board: &Board, copper: &[LayerId]) -> Vec<String> {
    let one = |(i, l): (usize, &LayerId)| {
        if i == 0 {
            return "Top".to_owned();
        }
        if i + 1 == copper.len() {
            return "Bottom".to_owned();
        }
        let Some(layer) = board.layers.get(l.0 as usize) else {
            return String::new();
        };
        if let Some(t) = &layer.title {
            return t.to_string();
        }
        let poured = |ground: bool| {
            board.zones.iter().any(|z| {
                let name = board
                    .nets
                    .get(z.net.0 as usize)
                    .map_or(String::new(), |n| n.name.to_uppercase());
                z.keepout.is_none()
                    && z.net != NetId::NONE
                    && z.layers.contains(*l)
                    && (name.contains("GND") || name.contains("VSS")) == ground
            })
        };
        let word = if poured(true) {
            "Ground"
        } else if poured(false) || layer.kind == LayerKind::Copper(CopperUse::Power) {
            "Power"
        } else {
            "Signal"
        };
        word.to_owned()
    };
    copper.iter().enumerate().map(one).collect()
}
