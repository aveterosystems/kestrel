//! Copies scenes, lights and results to the graphics card.

use std::sync::Arc;

use super::Renderer;
use crate::{
    board::{Light, Painting, Scene},
    gpu::{TooLarge, array_view, buffer, picture},
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;
const INDEX: wgpu::BufferUsages = wgpu::BufferUsages::INDEX;

/// A scene copied to the graphics card.
pub struct GpuScene {
    /// What it was copied from.
    pub scene: Arc<Scene>,
    pub(crate) prims: wgpu::Buffer,
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) indices: wgpu::Buffer,
    pub(super) marks: wgpu::Buffer,
    pub(super) letters: wgpu::TextureView,
}

impl GpuScene {
    /// Can run on a background thread.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene: Arc<Scene>) -> Result<Self, TooLarge> {
        let sizes = [
            size_of_val(&*scene.prims),
            size_of_val(&*scene.vertices),
            size_of_val(&*scene.indices),
            size_of_val(&*scene.marks),
        ];
        TooLarge::check(device, &sizes)?;
        let labels = &scene.labels;
        let letters = picture(device, queue, [labels.size[0], labels.size[1], 1], &labels.picture);
        Ok(Self {
            prims: buffer(device, &scene.prims, VERTEX),
            vertices: buffer(device, &scene.vertices, VERTEX),
            indices: buffer(device, &scene.indices, INDEX),
            marks: buffer(device, &scene.marks, VERTEX),
            letters: letters.create_view(&Default::default()),
            scene,
        })
    }

    /// Bytes it takes on the graphics card.
    pub fn bytes(&self) -> u64 {
        let [w, h] = self.scene.labels.size.map(u64::from);
        let buffers = [&self.prims, &self.vertices, &self.indices, &self.marks];
        buffers.map(|b| b.size()).iter().sum::<u64>() + w * h
    }
}

pub(super) struct GpuLight {
    pub light: Arc<Light>,
    /// When it was first drawn.
    pub from: Option<f64>,
    pub prims: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
}

impl Renderer {
    pub(super) fn upload_light(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        light: &Arc<Light>,
        from: Option<f64>,
    ) -> GpuLight {
        let field = light.field(device, queue);
        GpuLight {
            from,
            prims: buffer(device, &light.prims, VERTEX),
            vertices: buffer(device, &light.vertices, VERTEX),
            indices: buffer(device, &light.indices, INDEX),
            bind: self.flat.bind(device, &self.flat.lit_globals, &field),
            light: light.clone(),
        }
    }
}

impl Light {
    /// The distances in its filled areas, as a picture.
    pub(crate) fn field(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
        array_view(&match self.field.as_ref().filter(|f| !f.data.is_empty()) {
            Some(f) => {
                let size = [f.size[0] as u32, f.size[1] as u32, f.layers.len() as u32];
                picture(device, queue, size, &f.data)
            }
            None => picture(device, queue, [1, 1, 1], &[0]),
        })
    }
}

/// Results on the graphics card, as the 2D and the 3D view draw them.
pub(crate) struct GpuPainting {
    pub painting: Arc<Painting>,
    pub tiles: wgpu::Buffer,
    pub prims: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GpuPainting {
    /// Copies a painting to the graphics card.
    // shortcut: copied while drawing, up to 60 MB for the largest boards. Hand it to another thread if that shows.
    pub fn new(device: &wgpu::Device, p: &Arc<Painting>) -> Self {
        Self {
            tiles: buffer(device, &p.tiles, VERTEX),
            prims: buffer(device, &p.net.prims, VERTEX),
            vertices: buffer(device, &p.net.vertices, VERTEX),
            indices: buffer(device, &p.net.indices, INDEX),
            painting: p.clone(),
        }
    }
}
