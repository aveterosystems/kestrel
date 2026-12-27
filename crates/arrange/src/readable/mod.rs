//! The readable drawing.
//!
//! Parts are placed so that their wires come out short, with few bends and crossings, which are the marks of a
//! readable schematic that readers have been tested on (see `costs`). In reading order:
//! - `blocks`: parts that are always drawn the same way together, and every way to turn the others.
//! - `clusters`: which blocks are drawn as one connected piece.
//! - `scene`: one cluster, and what its nets need.
//! - `canvas`: the squared paper with what is on it, and `flood` the best way for a wire on it.
//! - `sketch`: a drawing on its way, `joining` its wires and names, and `placing` the place for one block.
//! - `search`: the best drawing of many.

mod blocks;
mod canvas;
mod clusters;
mod costs;
mod flood;
mod joining;
mod placing;
mod scene;
mod search;
mod sketch;

use std::sync::atomic::AtomicUsize;

use crate::circuit::Circuit;
use crate::patch::{Patch, Placed};
use crate::squares::Cell;
use crate::symbols::Mark;
use crate::{Error, Watch, plain};
use scene::Scene;
use search::Steps;
use sketch::Sketch;

/// One patch for each piece of the drawing that hangs together. `None` if it can't be drawn like this.
pub(crate) fn patches(circuit: &Circuit, watch: Watch) -> Result<Option<Vec<Patch>>, Error> {
    let blocks = blocks::blocks(circuit);
    let steps = Steps {
        watch,
        done: AtomicUsize::new(0),
        of: Steps::count(blocks.len()),
    };
    let mut patches = Vec::new();
    for cluster in clusters::clusters(circuit, &blocks) {
        let scene = Scene::new(circuit, &blocks, &cluster);
        let Some(sketch) = search::draw(&scene, &steps)? else {
            return Ok(None);
        };
        patches.push(patch(&scene, &sketch));
    }
    steps.finish();
    Ok(Some(patches))
}

fn patch(scene: &Scene, sketch: &Sketch) -> Patch {
    let mut patch = Patch::default();
    for block in 0..scene.blocks.len() {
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
            is_label: shape.is_label,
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
            is_label: false,
        })
    });
    marks.collect()
}
