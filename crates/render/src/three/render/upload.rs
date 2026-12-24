//! Copies scenes and lights to the graphics card.

use std::sync::Arc;

use ecad_model::*;
use glam::DVec3;

use super::Renderer;
use crate::{
    board::{GpuScene as FlatGpu, Light},
    gpu::{Stream, buffer},
    three::{
        parts::{GpuShape, Library, Progress, Shapes},
        scene::{Hole, Scene, VIA},
        shape::Shape,
    },
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;
const INDEX: wgpu::BufferUsages = wgpu::BufferUsages::INDEX;

/// A scene copied to the graphics card, with its parts as they arrive.
pub struct GpuScene {
    /// What it was copied from.
    pub scene: Arc<Scene>,
    pub(super) flat: Arc<FlatGpu>,
    pub(super) face: wgpu::Buffer,
    pub(super) face_indices: wgpu::Buffer,
    pub(super) walls: wgpu::Buffer,
    pub(super) holes: wgpu::Buffer,
    pub(in crate::three) block: Arc<GpuShape>,
    pub(super) shapes: Arc<Shapes>,
}

impl GpuScene {
    /// Can run on a background thread. `flat` is what the 2D canvas draws, and both share its buffers.
    pub fn new(device: &wgpu::Device, scene: Arc<Scene>, flat: Arc<FlatGpu>) -> Self {
        let block = Shape::block([0.0; 3], [1.0; 3], [0.42, 0.44, 0.47, 1.0]);
        Self {
            face: buffer(device, &scene.face.0, VERTEX),
            face_indices: buffer(device, &scene.face.1, INDEX),
            walls: buffer(device, &scene.walls, VERTEX),
            holes: buffer(device, &scene.holes, VERTEX),
            block: Arc::new(GpuShape::new(device, block)),
            shapes: Arc::default(),
            scene,
            flat,
        }
    }

    /// Starts to read the parts' models in the background. The board can be drawn meanwhile, and parts appear as
    /// they arrive. `wake` runs on another thread each time there is something new to draw.
    pub fn load(&mut self, device: &wgpu::Device, library: Library, wake: impl Fn() + Send + Sync + 'static) {
        self.shapes = Shapes::load(device, library, &self.scene.models, wake);
    }

    /// How many models are there and which could not be read.
    pub fn progress(&self) -> Progress {
        self.shapes.progress()
    }

    /// How high a part stands above the face it is mounted on, in nanometres. [`Scene::faces`] has the height of that.
    /// `None` without a model, or until it is there.
    pub fn height(&self, part: u32) -> Option<f64> {
        let below = self.scene.flat.board.footprints.get(part as usize)?.side == Side::Bottom;
        let face = self.scene.stack.faces()[below as usize];
        let shapes = self.shapes();
        let own = self.scene.placed.iter().filter(|p| p.part == part);
        let shapes = own.filter_map(|p| Some((shapes.get(p.model as usize)?.as_ref()?, &p.to)));
        let heights = shapes.flat_map(|(s, to)| {
            let corners = s.shape.corners.iter();
            corners.map(|c| to.transform_point3(DVec3::from(s.shape.place(c).map(f64::from))).z)
        });
        let up = |z: f64| (if below { face - z } else { z - face }) * MM as f64;
        heights.map(up).reduce(f64::max)
    }

    /// Bytes on the graphics card, without what is shared with the 2D canvas.
    pub fn bytes(&self) -> u64 {
        let own = [&self.face, &self.face_indices, &self.walls, &self.holes].map(|b| b.size());
        let shapes = self.shapes();
        let shapes = shapes.iter().flatten().map(|s| s.corners.size() + s.indices.size());
        own.iter().sum::<u64>() + shapes.sum::<u64>()
    }

    /// The shape of each model, once it is there.
    pub(in crate::three) fn shapes(&self) -> Vec<Option<Arc<GpuShape>>> {
        self.shapes.ready().1
    }
}

/// A lit net on the graphics card.
pub(super) struct GpuLight {
    pub light: Arc<Light>,
    /// When it was first drawn.
    pub from: Option<f64>,
    pub prims: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub holes: Vec<Hole>,
    /// Those in view.
    pub shown: Stream,
    /// For the picture, and for the rows along the cut.
    pub binds: [wgpu::BindGroup; 2],
}

impl GpuLight {
    /// Where the camera's centre is in the grid of distances, and how much of it one millimetre is.
    pub fn field(&self, centre: [f64; 3]) -> Option<[f32; 4]> {
        let field = self.light.field.as_ref()?;
        let wide = field.size.map(|n| field.square as f64 * n as f64);
        Some([
            ((centre[0] - field.min.x as f64) / wide[0]) as f32,
            ((centre[1] - field.min.y as f64) / wide[1]) as f32,
            (MM as f64 / wide[0]) as f32,
            (MM as f64 / wide[1]) as f32,
        ])
    }
}

impl Renderer {
    pub(super) fn upload_light(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        light: &Arc<Light>,
        from: Option<f64>,
    ) -> GpuLight {
        let field = light.field(device, queue);
        let is_lit = |h: &&Hole| light.nets.contains(&NetId(h.net & !VIA)) && h.plating > 0.0;
        let bind = |globals| self.layouts.bind_globals(device, globals, &self.sampler, &field);
        GpuLight {
            from,
            prims: buffer(device, &light.prims, VERTEX),
            vertices: buffer(device, &light.vertices, VERTEX),
            indices: buffer(device, &light.indices, INDEX),
            holes: scene.holes.iter().filter(is_lit).copied().collect(),
            shown: Stream::new(device),
            binds: self.globals.each_ref().map(bind),
            light: light.clone(),
        }
    }
}
