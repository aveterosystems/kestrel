//! Small things that belong to what is on the sheet already, joined to it by wires where the way is short and clear.

use std::collections::BTreeSet;

use ecad_nets::Page;

use super::blocks::Block;
use super::candidates::Floods;
use super::joining::join;
use super::patch;
use super::placing::{Limits, place};
use super::scene::Scene;
use super::sketch::{Sketch, Spot};
use super::standing::{paper, standing};
use crate::anchors::Anchors;
use crate::circuit::{Circuit, Reading};
use crate::patch::Patch;
use crate::squares::Cell;

/// The most parts of something that is small enough to go beside what is there.
const SMALL: usize = 3;
/// The most of them in one drawing. More are a circuit of their own.
const FEW: usize = 12;
/// How many places are tried with all wires.
const TRIES: usize = 8;

/// How far from its group something may stand, about 20 mm.
const NEAR: i32 = 16;

/// What goes beside others on the sheet, in its place there.
#[derive(Default)]
pub(crate) struct Beside {
    pub patch: Patch,
    /// The nets that are joined as they should be with that, also where they are on the sheet already.
    pub nets: BTreeSet<usize>,
}

/// Draws what can be joined to the sheet by a wire, and takes it out of the clusters.
pub(super) fn beside(reading: &Reading, blocks: &[Block], clusters: &mut Vec<Vec<usize>>) -> Beside {
    let circuit = &reading.circuit;
    let mut small: Vec<Vec<usize>> = clusters
        .iter()
        .filter(|one| belongs(reading, blocks, one))
        .cloned()
        .collect();
    if small.len() > FEW {
        small.clear();
    }
    // Places on the sheet that only need a wire between them, or a name.
    let is_open = |net: &usize| circuit.nets[*net].islands.iter().any(|island| !island.has_name);
    let open: Vec<usize> = (0..circuit.nets.len()).filter(is_open).collect();
    if small.is_empty() && open.is_empty() {
        return Beside::default();
    }
    let page = Page {
        schematic: &reading.loose.schematic,
        instance: reading.instance,
        nets: None,
    };
    let size = paper(ecad_nets::paper(&page.sheet().title.paper));
    // A pin that isn't on the grid gets its flag elsewhere.
    let has_all = |net: &usize| {
        let mut left = circuit.nets[*net].islands.iter().filter(|island| !island.has_name);
        left.all(|island| {
            let anchors = Anchors::of(&page, &reading.nets, island, &reading.loose.chosen);
            let pins = anchors.pins.iter().map(|pin| pin.0);
            pins.chain(anchors.wires.iter().map(|wire| wire.0))
                .any(|at| Cell::at(at).is_some())
        })
    };
    // Supplies that have no room for a sign where they begin, or that need their symbols somewhere.
    let mut anywhere: BTreeSet<usize> = open.iter().copied().collect();
    loop {
        let there = standing(reading, &page, &anywhere);
        let all: Vec<Block> = blocks.iter().cloned().chain([there]).collect();
        let cluster: Vec<usize> = [blocks.len()]
            .into_iter()
            .chain(small.iter().flatten().copied())
            .collect();
        let scene = Scene::new(circuit, &all, &cluster);
        let sketch = draw(&scene, size, &open);
        let first = small.iter().scan(1, |next, cluster| {
            *next += cluster.len();
            Some(*next - cluster.len())
        });
        let is_joined = |(first, cluster): (usize, &Vec<usize>)| {
            let own = first..first + cluster.len();
            sketch.as_ref().is_some_and(|sketch| {
                is_joined(&scene, sketch, own.clone()) && is_by_its_group(reading, &scene, sketch, own)
            })
        };
        let joined: Vec<bool> = std::iter::zip(first, &small).map(is_joined).collect();
        if let Some(sketch) = sketch.filter(|_| joined.iter().all(|joined| *joined)) {
            clusters.retain(|cluster| !small.contains(cluster));
            let nets = small.iter().flatten().flat_map(|&n| blocks[n].nets.iter().copied());
            let nets = nets.filter(|&net| !scene.is_supply(net) || open.contains(&net));
            return Beside {
                patch: patch(&scene, &sketch),
                nets: nets.chain(open.iter().copied()).filter(|net| has_all(net)).collect(),
            };
        }
        if small.is_empty() {
            return Beside::default();
        }
        let left = std::iter::zip(&small, &joined).filter(|(_, joined)| !**joined);
        let nets = nets_of_signs(circuit, left.flat_map(|(cluster, _)| pieces_of(blocks, cluster)));
        // shortcut: a pin with the symbol of its supply right on it has no room for a sign, so that one goes elsewhere on
        // the net or stands alone. Draw the symbol again once that is seen where nothing else is on the net.
        if !nets.is_subset(&anywhere) {
            anywhere.extend(nets);
            continue;
        }
        let mut joined = joined.into_iter();
        small.retain(|_| joined.next().unwrap_or(false));
        if small.is_empty() && open.is_empty() {
            return Beside::default();
        }
    }
}

fn pieces_of(blocks: &[Block], cluster: &[usize]) -> Vec<usize> {
    cluster.iter().flat_map(|&n| blocks[n].pieces.clone()).collect()
}

/// Whether a cluster is small and has something to do with what is on the sheet.
fn belongs(reading: &Reading, blocks: &[Block], cluster: &[usize]) -> bool {
    let circuit = &reading.circuit;
    let pieces = pieces_of(blocks, cluster);
    let may_go = |&n: &usize| {
        let piece = &circuit.pieces[n];
        piece.is_sign() || piece.group.is_none() || reading.stands_at(piece).is_some()
    };
    let mut nets = cluster.iter().flat_map(|&n| &blocks[n].nets);
    pieces.len() <= SMALL && pieces.iter().all(may_go) && nets.any(|&net| !circuit.nets[net].islands.is_empty())
}

/// The nets of those pieces that are signs of KiCad's own.
fn nets_of_signs(circuit: &Circuit, pieces: impl Iterator<Item = usize>) -> BTreeSet<usize> {
    let signs = pieces.map(|n| &circuit.pieces[n]).filter(|piece| piece.is_sign());
    signs
        .flat_map(|piece| piece.pins.iter().filter_map(|pin| pin.net))
        .collect()
}

/// Puts one block after another beside what stands there, and joins or names what is `open`.
fn draw(scene: &Scene, size: Cell, open: &[usize]) -> Option<Sketch> {
    let mut sketch = Sketch::new(scene, size);
    let mut floods = Floods::default();
    let spot = Spot {
        variant: 0,
        at: Cell::default(),
        cost: 0,
    };
    sketch.put(scene, 0, spot);
    let limits = Limits {
        air: 0,
        most: i32::MAX,
        tries: TRIES,
    };
    let all = (1..scene.blocks.len()).all(|block| place(&mut sketch, scene, &mut floods, block, limits));
    open.iter()
        .for_each(|&net| join(&mut sketch, scene, floods.first(), net));
    all.then_some(sketch)
}

/// Whether a wire leads from some blocks to what was on the sheet before.
fn is_joined(scene: &Scene, sketch: &Sketch, blocks: std::ops::Range<usize>) -> bool {
    blocks.into_iter().any(|block| {
        let Some((variant, spot)) = sketch.variant(scene, block) else {
            return false;
        };
        variant.joints.iter().any(|joint| {
            let cell = joint.places[0].0 + spot.at;
            let parts = sketch.parts(scene, joint.net);
            parts.iter().any(|part| part.is_standing && part.cells.contains(&cell))
        })
    })
}

/// Whether some blocks stand by the group and in the section they belong to. One of KiCad's own signs goes wherever its net does.
fn is_by_its_group(reading: &Reading, scene: &Scene, sketch: &Sketch, mut blocks: std::ops::Range<usize>) -> bool {
    blocks.all(|block| {
        let piece = &scene.circuit.pieces[scene.blocks[block].pieces[0]];
        let Some((variant, spot)) = sketch.variant(scene, block) else {
            return true;
        };
        let area = variant.area().moved(spot.at);
        let there = reading.stands_at(piece).filter(|_| !piece.is_sign());
        let sections = reading.sections.as_ref();
        there.is_none_or(|there| area.gap(&there) <= NEAR)
            && sections.is_none_or(|sections| sections.holds(piece.section, area))
    })
}
