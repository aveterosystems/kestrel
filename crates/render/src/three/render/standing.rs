//! Parts as they stand on the board, but for what the view decides.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use glam::{DAffine3, DQuat, DVec3, Vec3};

use super::{GpuScene, Renderer};
use crate::{
    board::Item,
    serial::Serial,
    three::{parts::GpuShape, scene::Scene, view::View},
};

/// A part as the graphics card takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Instance {
    pub rows: [[f32; 4]; 3],
    /// For normals. The last numbers are how solid it is, whether it is selected, and its side.
    pub normals: [[f32; 4]; 3],
}

/// One shape of a part, ready to draw.
pub(super) struct Stand {
    pub part: u32,
    pub side: Side,
    pub shape: Arc<GpuShape>,
    /// Which run of equal shapes it belongs to.
    pub group: usize,
    /// It stands for a part whose model is not there: Kestrel's own, or a plain block.
    pub block: bool,
    /// The part is not marked "Do not place".
    pub placed: bool,
    pub instance: Instance,
    /// The middle in millimetres from the scene's origin, and how far it reaches.
    pub middle: DVec3,
    pub reach: f64,
}

impl Stand {
    /// A plain block for a part that no family fits, drawn see-through.
    pub fn plain(&self) -> bool {
        self.block && self.group == usize::MAX
    }

    /// Whether it is on show at all, solid or see-through.
    pub fn shows(&self, view: &View) -> bool {
        (self.placed || view.not_placed) && (!self.block || view.blocks)
    }
}

/// All parts of a scene, equal shapes next to each other, and of those the ones that are placed.
#[derive(Default)]
pub(super) struct Standing {
    /// The scene, and how many shapes it had.
    pub key: (Serial, usize),
    pub all: Vec<Stand>,
    /// How far down and up they reach in millimetres.
    pub reach: [f64; 2],
}

impl Standing {
    /// Runs of parts to draw together: of one shape, and all placed or all not.
    pub fn runs(&self) -> impl Iterator<Item = &[Stand]> {
        self.all.chunk_by(|a, b| (a.group, a.placed) == (b.group, b.placed))
    }
}

impl Renderer {
    /// Finds out where all parts stand, once more when new ones have arrived.
    pub(super) fn stand(&mut self, gpu: &GpuScene) {
        let key = (gpu.scene.serial, gpu.shapes.loaded());
        if self.standing.key == key {
            return;
        }
        let all = stand_all(gpu);
        let [mut high, mut low] = gpu.scene.stack.faces();
        for s in &all {
            (low, high) = (low.min(s.middle.z - s.reach), high.max(s.middle.z + s.reach));
        }
        self.standing = Standing {
            key,
            all,
            reach: [low, high],
        };
    }
}

/// How solid a plain block is, so that one big part cannot hide the board.
const BLOCK: f32 = 0.35;

fn stand_all(gpu: &GpuScene) -> Vec<Stand> {
    let scene = &*gpu.scene;
    let shapes = gpu.shapes();
    let mut out: Vec<Stand> = vec![];
    for p in &scene.placed {
        if let Some(Some(shape)) = shapes.get(p.model as usize) {
            out.push(Stand {
                group: p.model as usize,
                ..Stand::new(scene, p.part, shape, &p.to, p.opacity)
            });
        }
    }
    for (i, stand_in) in gpu.stand_ins().into_iter().enumerate() {
        let Some((shape, to, group)) = stand_in else { continue };
        let solid = if group.is_some() { 1.0 } else { BLOCK };
        out.push(Stand {
            block: true,
            group: group.map_or(usize::MAX, |g| scene.models.len() + g),
            ..Stand::new(scene, i as u32, &shape, &to, solid)
        });
    }
    out.sort_by_key(|s| (s.group, s.placed));
    out
}

impl Stand {
    fn new(scene: &Scene, part: u32, shape: &Arc<GpuShape>, to: &DAffine3, solid: f32) -> Self {
        let [min, max] = [shape.shape.min, shape.shape.max].map(|v| Vec3::from(v).as_dvec3());
        let boxed = *to * DAffine3::from_scale_rotation_translation(max - min, DQuat::IDENTITY, min);
        // Across a surface directions scale the other way from places.
        let normals = to.matrix3.inverse().transpose();
        let normals = if normals.is_finite() { normals } else { to.matrix3 };
        let footprint = &scene.flat.board.footprints[part as usize];
        let side = footprint.side;
        let ends = [solid, 0.0, if side == Side::Bottom { -1.0 } else { 1.0 }];
        let m = &boxed.matrix3;
        let long = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.length_squared());
        Self {
            part,
            side,
            shape: shape.clone(),
            group: usize::MAX,
            block: false,
            placed: !footprint.flags.do_not_fit,
            instance: Instance {
                rows: [0, 1, 2].map(|i| m.row(i).extend(boxed.translation[i]).as_vec4().to_array()),
                normals: [0, 1, 2].map(|i| normals.row(i).as_vec3().extend(ends[i]).to_array()),
            },
            middle: to.transform_point3((min + max) / 2.0),
            reach: long.iter().sum::<f64>().sqrt() / 2.0,
        }
    }
}

/// Where a plain block for a part goes: over its courtyard or else its pads, from the board up.
pub(in crate::three) fn block_place(scene: &Scene, part: u32) -> Option<DAffine3> {
    let footprint = scene.flat.board.footprints.get(part as usize)?;
    let r = Item::Footprint(part).bounds(&scene.flat.board);
    // One that names no model has nothing to stand there, such as a hole.
    if r.is_empty() || footprint.pads.is_empty() || footprint.models.is_empty() {
        return None;
    }
    let origin = scene.flat.origin;
    let [x, y] = [to_mm(r.min.x - origin.x), to_mm(r.min.y - origin.y)];
    let wide = [to_mm(r.max.x - r.min.x), to_mm(r.max.y - r.min.y)];
    let tall = (wide[0].min(wide[1]) * 0.4).clamp(0.4, 4.0);
    let [top, bottom] = scene.stack.lands();
    let z = if footprint.side == Side::Bottom {
        bottom - tall
    } else {
        top
    };
    Some(DAffine3::from_scale_rotation_translation(
        DVec3::new(wide[0], wide[1], tall),
        DQuat::IDENTITY,
        DVec3::new(x, y, z),
    ))
}
