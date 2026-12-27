//! What the 3D view needs beside the 2D scene. Slow work, so it belongs on a background thread.
//!
//! - `body`: the board's face and the side around it
//! - `holes`: its holes, which barrels stand in

mod body;
mod holes;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, sync::Arc};

use ecad_model::*;
use glam::DAffine3;
use rayon::prelude::*;

use crate::{
    board::{self, scene::edge::edge_rings},
    geometry,
    mesh::Local,
    serial::Serial,
    three::{
        camera::Volume,
        generic::{Generic, generic},
        parts::{Placed, place},
        stack::Stack,
    },
};
pub(super) use body::Wall;
use body::{Body, ring};
pub(super) use holes::{Hole, VIA};

/// A board as the 3D view draws it, but for its models.
pub struct Scene {
    pub(crate) serial: Serial,
    /// What the 2D canvas draws.
    pub flat: Arc<board::Scene>,
    /// The heights of everything.
    pub stack: Stack,
    /// The board's face, corners in millimetres and triangles.
    pub(crate) face: (Vec<[f32; 2]>, Vec<u32>),
    pub(crate) walls: Vec<Wall>,
    /// Holes of parts first, then vias.
    pub(crate) holes: Vec<Hole>,
    /// How many are the first kind.
    pub(crate) open: u32,
    pub(crate) placed: Vec<Placed>,
    /// Paths as written, and the first part that uses each.
    pub(crate) models: Vec<(Arc<str>, u32)>,
    /// For each part that names a model, Kestrel's own for when that cannot be shown, and where it stands.
    pub(crate) generic: Vec<Option<(Generic, DAffine3)>>,
}

impl Scene {
    /// Everything but the models themselves, which [`GpuScene::load`](super::GpuScene::load) brings later.
    pub fn build(flat: Arc<board::Scene>) -> Self {
        let board = &flat.board;
        let stack = Stack::new(board);
        let origin = flat.origin;
        let (holes, open) = holes::holes(board, origin);
        let mut rings: Vec<_> = edge_rings(board).iter().map(|r| ring(r, origin)).collect();
        if rings.is_empty() {
            rings = vec![ring(&geometry::corners(&flat.outline), origin)];
        }
        let Body { face, walls } = Body::new(&rings, &holes[..open as usize]);
        let (placed, models) = parts(board, origin, stack.lands());
        let generic = generics(board, origin, stack.lands());
        Self {
            serial: Serial::new(),
            stack,
            face,
            walls,
            holes,
            open,
            placed,
            models,
            generic,
            flat,
        }
    }

    /// The board without its parts, in nanometres.
    pub fn volume(&self) -> Volume {
        let r = self.flat.outline;
        let [top, bottom] = self.stack.faces().map(|z| z * MM as f64);
        Volume {
            min: [r.min.x as f64, r.min.y as f64, bottom],
            max: [r.max.x as f64, r.max.y as f64, top],
        }
    }

    /// The heights of the board's top and bottom face, in nanometres. The 2D camera shows one or the other.
    pub fn faces(&self) -> [f64; 2] {
        self.stack.faces().map(|z| z * MM as f64)
    }

    /// How high the top of a copper layer is with the layers `spread` apart, in nanometres.
    pub fn height_of(&self, layer: LayerId, spread: f64) -> Option<f64> {
        let i = self.stack.copper.iter().position(|l| *l == layer)?;
        let up = (self.stack.copper.len() - 1) as f64 / 2.0 - i as f64;
        Some(self.stack.copper_at(i)[0] * MM as f64 + up * spread)
    }
}

/// Seen from the origin of the scene, in millimetres. Good to 10 nm across a board half a metre wide.
pub fn mm(p: Local) -> [f32; 2] {
    p.map(|v| (v as f64 / MM as f64) as f32)
}

/// Where the models of parts stand, and which there are: paths as written, and the first part that uses each.
fn parts(board: &Board, origin: Point, lands: [f64; 2]) -> (Vec<Placed>, Vec<(Arc<str>, u32)>) {
    let mut models: Vec<(Arc<str>, u32)> = vec![];
    let mut known: HashMap<Arc<str>, u32> = HashMap::new();
    let mut placed = vec![];
    for (i, f) in board.footprints.iter().enumerate() {
        for m in f.models.iter().filter(|m| m.visible && m.opacity > 0.0) {
            let model = *known.entry(m.path.clone()).or_insert_with(|| {
                models.push((m.path.clone(), i as u32));
                models.len() as u32 - 1
            });
            let to = place(f, m, origin, lands);
            if to.is_finite() {
                placed.push(Placed {
                    part: i as u32,
                    model,
                    to,
                    opacity: m.opacity.clamp(0.0, 1.0) as f32,
                });
            }
        }
    }
    (placed, models)
}

/// Kestrel's own model for each part that names one, and where it stands, which is where a model with no offset,
/// turn or scale would.
fn generics(board: &Board, origin: Point, lands: [f64; 2]) -> Vec<Option<(Generic, DAffine3)>> {
    let plain = Model3d {
        path: Arc::from(""),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    };
    let one = |f: &Footprint| {
        let to = place(f, &plain, origin, lands);
        let named = !f.models.is_empty() && to.is_finite();
        Some((generic(f, &board.layers).filter(|_| named)?, to))
    };
    board.footprints.par_iter().map(|f| one(f)).collect()
}
