//! Stripes on the things that are at fault, so that it shows what an error is about and not only where it is.

use std::sync::Arc;

use ecad_model::*;

use super::{
    Renderer,
    outlines::{around, class_of},
};
use crate::{
    board::{Fault, Patch, Scene, View, items::solids},
    flat::{
        palette::Palette,
        prims::{Ink, Prim},
    },
    geometry::Solid,
    serial::Serial,
};

/// Pixels from one stripe to the next.
pub(super) const STRIPES: f32 = 7.0;
/// Pixels of the line round a thing.
const RIM: f32 = 1.4;

/// What the stripes were made from: the faults, the scene, what has changed since, the pixel ratio, and
/// whether they are seen from afar.
pub(super) type Striped = (Arc<Vec<Fault>>, Serial, Option<Arc<Patch>>, f32, bool);

impl Renderer {
    /// These change only when the checks have run or the board has, so they are kept. From afar the counts of the marks
    /// say enough, and stripes on many small things would only be noise.
    pub(super) fn write_faults(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        view: &View,
        is_from_afar: bool,
    ) {
        let patch = view.patch.as_ref().map(|p| p.patch.clone());
        let is_same = |(faults, serial, was, ratio, afar): &Striped| {
            Arc::ptr_eq(faults, &view.faults)
                && *afar == is_from_afar
                && (*serial, *ratio) == (scene.serial, view.pixel_ratio)
                && was.as_ref().map(Arc::as_ptr) == patch.as_ref().map(Arc::as_ptr)
        };
        if self.striped.as_ref().is_some_and(is_same) {
            return;
        }
        let board = patch.as_ref().map_or(&scene.board, |p| &p.board);
        let mut out = vec![];
        for fault in view.faults.iter().filter(|_| !is_from_afar) {
            stripe(board, scene.origin, fault, view.pixel_ratio, &mut out);
        }
        self.faults.write(device, queue, &out);
        self.striped = Some((view.faults.clone(), scene.serial, patch, view.pixel_ratio, is_from_afar));
    }
}

/// Areas and texts only get a line round them, as stripes would hide what lies in them.
// shortcut: so do pads with an outline of their own, until filled outlines can be striped.
fn stripe(board: &Board, origin: Point, fault: &Fault, ratio: f32, out: &mut Vec<Ink>) {
    let colour = if fault.is_error {
        Palette::Flag
    } else {
        Palette::WarningFlag
    };
    let shapes = solids(board, fault.item);
    let is_outline = shapes.iter().any(|solid| matches!(solid, Solid::Poly(_)));
    for solid in shapes.iter().filter(|_| !is_outline) {
        out.extend(Prim::new(solid, class_of(fault.item), 0, origin).map(|prim| Ink {
            prim,
            colour: colour as u32,
            dash: -STRIPES * ratio,
            ..Default::default()
        }));
    }
    around(board, origin, fault.item, colour, 0.0, RIM * ratio, out);
}
