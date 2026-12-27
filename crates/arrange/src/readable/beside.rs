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
use crate::circuit::{NetKind, Reading};
use crate::patch::Patch;
use crate::squares::Cell;

/// The most parts of something that is small enough to go beside what is there.
const SMALL: usize = 3;
/// The most of them in one drawing. More are a circuit of their own.
const FEW: usize = 12;
/// How many places are tried with all wires.
const TRIES: usize = 8;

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
    let pieces = |cluster: &[usize]| -> Vec<usize> { cluster.iter().flat_map(|&n| blocks[n].pieces.clone()).collect() };
    let is_on_sheet = |&net: &usize| !circuit.nets[net].islands.is_empty();
    let belongs = |cluster: &Vec<usize>| {
        let pieces = pieces(cluster);
        let mut nets = cluster.iter().flat_map(|&n| &blocks[n].nets);
        pieces.len() <= SMALL && pieces.iter().all(|&n| circuit.pieces[n].group.is_none()) && nets.any(is_on_sheet)
    };
    let mut small: Vec<Vec<usize>> = clusters.iter().filter(|cluster| belongs(cluster)).cloned().collect();
    // Two places on the sheet that only a wire has to join.
    let is_between = |net: &usize| {
        let one = &circuit.nets[*net];
        one.kind == NetKind::Signal && !one.islands.is_empty() && !blocks.iter().any(|block| block.nets.contains(net))
    };
    let between: Vec<usize> = (0..circuit.nets.len()).filter(is_between).collect();
    if small.len() > FEW || small.is_empty() && between.is_empty() {
        return Beside::default();
    }
    let page = Page {
        schematic: &reading.loose.schematic,
        instance: reading.instance,
        nets: None,
    };
    let all: Vec<Block> = blocks.iter().cloned().chain([standing(reading, &page)]).collect();
    let size = paper(ecad_nets::paper(&page.sheet().title.paper));
    loop {
        let cluster: Vec<usize> = [blocks.len()]
            .into_iter()
            .chain(small.iter().flatten().copied())
            .collect();
        let scene = Scene::new(circuit, &all, &cluster);
        let sketch = draw(&scene, size, &between);
        let first = small.iter().scan(1, |next, cluster| {
            *next += cluster.len();
            Some(*next - cluster.len())
        });
        let is_joined = |(first, cluster): (usize, &Vec<usize>)| {
            sketch
                .as_ref()
                .is_some_and(|sketch| is_joined(&scene, sketch, first..first + cluster.len()))
        };
        let joined: Vec<bool> = std::iter::zip(first, &small).map(is_joined).collect();
        if let Some(sketch) = sketch.filter(|_| joined.iter().all(|joined| *joined)) {
            clusters.retain(|cluster| !small.contains(cluster));
            let nets = small.iter().flatten().flat_map(|&n| blocks[n].nets.iter().copied());
            return Beside {
                patch: patch(&scene, &sketch),
                nets: nets.chain(between).filter(|&net| !scene.is_supply(net)).collect(),
            };
        }
        if small.is_empty() {
            return Beside::default();
        }
        let mut joined = joined.into_iter();
        small.retain(|_| joined.next().unwrap_or(false));
        if small.is_empty() && between.is_empty() {
            return Beside::default();
        }
    }
}

/// Puts one block after another beside what stands there.
fn draw(scene: &Scene, size: Cell, between: &[usize]) -> Option<Sketch> {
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
    between
        .iter()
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
