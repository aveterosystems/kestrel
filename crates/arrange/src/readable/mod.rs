//! The readable drawing.
//!
//! Parts are placed so that their wires come out short, with few bends and crossings, which are the marks of a
//! readable schematic that readers have been tested on (see `costs`). In reading order:
//! - `blocks`: parts that are always drawn the same way together, and every way to turn the others.
//! - `clusters`: which blocks are drawn as one connected piece.
//! - `scene`: one cluster, and what its nets need.
//! - `canvas`: the squared paper with what is on it, `sums` of that, and `flood` the best way for a wire on it.
//! - `sketch`: a drawing on its way, and `joining` its wires and names.
//! - `placing`: the best place for one block, out of the `candidates` by an `estimate`.
//! - `beside`: small things that are joined to what is on the sheet, which is a block of its own (`standing`).
//! - `search`: the best drawing of many, with an `effort` that goes by its size, and `progress` how far
//!   that is.

mod beside;
mod blocks;
mod candidates;
mod canvas;
mod clusters;
mod costs;
mod effort;
mod estimate;
mod flood;
mod joining;
mod placing;
mod progress;
mod scene;
mod search;
mod sketch;
mod standing;
mod sums;

use rayon::prelude::*;

use crate::circuit::{Circuit, Reading};
use crate::patch::{Patch, Placed};
use crate::squares::Cell;
use crate::symbols::{Mark, Says};
use crate::{Error, Watch, plain};
pub(crate) use beside::Beside;
use effort::Effort;
use progress::Steps;
use scene::Scene;
use sketch::Sketch;

/// A drawing in pieces.
pub(crate) struct Readable {
    /// What has its place on the sheet.
    pub beside: Beside,
    /// One patch for each piece that hangs together, to put wherever there is room.
    pub patches: Vec<Patch>,
}

/// Draws a circuit in pieces of at most so many parts, with small things beside what they belong to on the sheet if
/// `may_join` says so. `None` if it can't be drawn like this.
pub(crate) fn draw(reading: &Reading, may_join: bool, most: usize, watch: Watch) -> Result<Option<Readable>, Error> {
    let circuit = &reading.circuit;
    let blocks = blocks::blocks(circuit);
    let mut clusters = clusters::clusters(circuit, &blocks, most);
    let beside = if may_join {
        beside::beside(reading, &blocks, &mut clusters)
    } else {
        Beside::default()
    };
    let scenes: Vec<Scene> = clusters.iter().map(|one| Scene::new(circuit, &blocks, one)).collect();
    let steps = Steps::new(watch, scenes.iter().map(|scene| Effort::on(scene).steps(scene)).sum());
    let patches = scenes
        .par_iter()
        .map(|scene| Ok(search::draw(scene, &steps)?.map(|sketch| patch(scene, &sketch))));
    let patches: Vec<Option<Patch>> = patches.collect::<Result<_, Error>>()?;
    steps.finish();
    let patches: Option<Vec<Patch>> = patches.into_iter().collect();
    Ok(patches.map(|patches| Readable { beside, patches }))
}

fn patch(scene: &Scene, sketch: &Sketch) -> Patch {
    let mut patch = Patch::default();
    for block in (0..scene.blocks.len()).filter(|&block| !scene.blocks[block].is_standing()) {
        let Some((variant, spot)) = sketch.variant(scene, block) else {
            continue;
        };
        for (piece, at, outline) in &variant.parts {
            let placed = Placed {
                piece: *piece,
                at: *at + spot.at,
                outline: outline.clone(),
            };
            patch.marks.extend(loose_pins(scene.circuit, &placed));
            patch.symbols.push(placed);
        }
        patch.solid.extend(variant.solid.iter().map(|area| area.moved(spot.at)));
        let wires = variant
            .wires
            .iter()
            .map(|(_, path)| path.iter().map(|&cell| cell + spot.at).collect::<Vec<Cell>>());
        patch.wires.extend(wires);
    }
    patch.wires.extend(sketch.routes.iter().map(|route| route.path.clone()));
    for flag in &sketch.flags {
        let shape = &scene.nets[flag.net].flags[flag.shape];
        patch.solid.extend(shape.rooms.iter().map(|area| area.moved(flag.at)));
        patch.marks.push(Mark {
            net: flag.net,
            at: flag.at.point(),
            way: shape.way,
            says: Says::name(shape.is_label),
        });
    }
    patch
}

/// The flags of pins that are not on the grid, right at their ends.
fn loose_pins(circuit: &Circuit, placed: &Placed) -> Vec<Mark> {
    let pins = std::iter::zip(&circuit.pieces[placed.piece].pins, &placed.outline.pins);
    let loose = pins.filter(|(_, place)| place.cell.is_none());
    let marks = loose.filter_map(|(pin, place)| {
        let net = pin.net?;
        Some(Mark {
            net,
            at: place.at + placed.at.point(),
            way: plain::best_way(&circuit.nets[net].flag, place.way),
            says: Says::Name,
        })
    });
    marks.collect()
}
