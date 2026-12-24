//! What the board says about its copper, nets and parts.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use ecad_model::{Board, CopperUse, LayerId, LayerKind, NetId, Nm, Point, Rect, ShapeKind, StackKind};

use crate::design::{
    electrical::{ampacity, foil},
    facts::{BomLine, NetFacts},
    names::{by_name, footprint_name, length, net_short},
};

/// The copper layers in the order they lie in. KiCad numbers its copper from the front, the back, then inwards, so
/// the order comes from the stack where there is one.
pub(super) fn copper_from_the_top(board: &Board) -> Vec<LayerId> {
    let stack = board.stackup.iter().filter_map(|s| match s.kind {
        StackKind::Copper(layer) => Some(layer),
        _ => None,
    });
    let mut copper: Vec<LayerId> = stack.collect();
    if copper.is_empty() {
        copper = board.copper().collect();
        copper.sort_by_key(|l| (board.layers[l.0 as usize].side as u8, l.0));
    }
    copper
}

/// The outer layers are named for where they are, and the inner ones for what they carry: the
/// user's own title, else ground or power by the areas poured there.
pub(super) fn roles(board: &Board, copper: &[LayerId]) -> Vec<String> {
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

/// The tracks, vias and pins of every net, by its number.
pub(super) fn net_facts(board: &Board, copper: &[LayerId]) -> Vec<NetFacts> {
    let blank = NetFacts {
        by_layer: vec![(0., 0); copper.len()],
        ..Default::default()
    };
    let mut nets = vec![blank; board.nets.len()];
    for track in board.tracks.iter() {
        let Some(net) = nets.get_mut(track.net.0 as usize) else {
            continue;
        };
        let long = length(track);
        let outer = copper.first() == Some(&track.layer) || copper.last() == Some(&track.layer);
        let amps = ampacity(track.width, foil(board, track.layer), outer);
        net.width = if net.tracks == 0 {
            (track.width, track.width)
        } else {
            (net.width.0.min(track.width), net.width.1.max(track.width))
        };
        net.tracks += 1;
        net.amps = Some(net.amps.map_or(amps, |a| a.min(amps)));
        if let Some(i) = copper.iter().position(|c| *c == track.layer) {
            net.by_layer[i].0 += long;
            net.by_layer[i].1 += 1;
        }
    }
    for via in board.vias.iter() {
        if let Some(net) = nets.get_mut(via.net.0 as usize) {
            net.vias += 1;
        }
    }
    for (part, footprint) in board.footprints.iter().enumerate() {
        let mut seen: Vec<(&str, NetId)> = vec![];
        for (i, pad) in footprint.pads.iter().enumerate() {
            if pad.net != NetId::NONE && !seen.contains(&(&*pad.number, pad.net)) {
                seen.push((&pad.number, pad.net));
                if let Some(net) = nets.get_mut(pad.net.0 as usize) {
                    net.pins.push((part, i));
                }
            }
        }
    }
    nets
}

/// The nets by name. One that an edit of the schematic brought stays on the board when the edit is undone, so what
/// nothing uses is left out.
pub(super) fn nets_to_list(board: &Board, facts: &[NetFacts], drawn: &[NetId]) -> Vec<NetId> {
    let mut used: HashSet<NetId> = drawn.iter().copied().collect();
    used.extend(board.zones.iter().map(|zone| zone.net));
    let has_copper = |n: &NetId| {
        let facts = facts.get(n.0 as usize);
        facts.is_some_and(|f| f.tracks + f.vias + f.pins.len() > 0)
    };
    let short: Vec<String> = board.nets.iter().map(|n| net_short(&n.name)).collect();
    let mut list: Vec<NetId> = (1..board.nets.len() as u32)
        .map(NetId)
        .filter(|n| !board.nets[n.0 as usize].name.starts_with("unconnected-"))
        .filter(|n| used.contains(n) || has_copper(n))
        .collect();
    list.sort_by(|x, y| by_name(&short[x.0 as usize], &short[y.0 as usize]));
    list
}

pub(crate) fn parts(board: &Board) -> Vec<usize> {
    let footprints = &board.footprints;
    let mut list: Vec<usize> = (0..footprints.len())
        .filter(|&i| !footprints[i].pads.is_empty() && !footprints[i].reference().is_empty())
        .collect();
    list.sort_by(|x, y| by_name(footprints[*x].reference(), footprints[*y].reference()));
    list
}

/// The parts to buy, with those of the same value and footprint on one line.
pub(crate) fn bom(board: &Board, parts: &[usize]) -> Vec<BomLine> {
    let mut groups: BTreeMap<(&str, &str), Vec<usize>> = BTreeMap::new();
    for &part in parts {
        let footprint = &board.footprints[part];
        if !footprint.flags.not_in_bom {
            let group = (footprint.value(), &*footprint.library);
            groups.entry(group).or_default().push(part);
        }
    }
    let line = |((value, library), parts): ((&str, &str), Vec<usize>)| {
        let refs: Vec<_> = parts.iter().map(|i| board.footprints[*i].reference()).collect();
        BomLine {
            refs: refs.join(" "),
            value: value.to_owned(),
            footprint: footprint_name(library).to_owned(),
            about: board.footprints[parts[0]]
                .description
                .as_deref()
                .unwrap_or("")
                .to_owned(),
            parts,
        }
    };
    let mut bom: Vec<BomLine> = groups.into_iter().map(line).collect();
    bom.sort_by(|x, y| by_name(&x.refs, &y.refs));
    bom
}

pub(super) fn part_of_reference(board: &Board) -> HashMap<Arc<str>, usize> {
    let mut parts = HashMap::new();
    for (i, footprint) in board.footprints.iter().enumerate() {
        parts.entry(footprint.reference().into()).or_insert(i);
    }
    parts
}

pub(super) fn outline_size(board: &Board) -> Option<(Nm, Nm)> {
    let mut edge = Rect::EMPTY;
    for shape in board.shapes.iter() {
        let layer = board.layers.get(shape.layer.0 as usize);
        if layer.is_some_and(|l| l.kind == LayerKind::Edge) {
            corners(&shape.kind).into_iter().for_each(|p| edge.add(p));
        }
    }
    (!edge.is_empty()).then(|| (edge.max.x - edge.min.x, edge.max.y - edge.min.y))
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
