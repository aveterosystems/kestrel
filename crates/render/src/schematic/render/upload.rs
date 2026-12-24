//! Copies sheets and their lights to the graphics card.

use std::sync::Arc;

use crate::{
    gpu::{TooLarge, buffer},
    schematic::{SheetLight, SheetScene, steps::Drawing},
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;

/// A scene copied to the graphics card.
pub struct GpuSheet {
    /// What it was copied from.
    pub scene: Arc<SheetScene>,
    pub(super) drawing: GpuDrawing,
}

pub(super) struct GpuDrawing {
    pub inks: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GpuDrawing {
    fn new(device: &wgpu::Device, d: &Drawing) -> Self {
        Self {
            inks: buffer(device, &d.inks, VERTEX),
            vertices: buffer(device, &d.vertices, VERTEX),
            indices: buffer(device, &d.indices, wgpu::BufferUsages::INDEX),
        }
    }
}

impl GpuSheet {
    /// Can run on a background thread.
    pub fn new(device: &wgpu::Device, scene: Arc<SheetScene>) -> Result<Self, TooLarge> {
        let d = &scene.drawing;
        let sizes = [
            size_of_val(&*d.inks),
            size_of_val(&*d.vertices),
            size_of_val(&*d.indices),
        ];
        TooLarge::check(device, &sizes)?;
        Ok(Self {
            drawing: GpuDrawing::new(device, d),
            scene,
        })
    }

    /// Bytes it takes on the graphics card.
    pub fn bytes(&self) -> u64 {
        let d = &self.drawing;
        d.inks.size() + d.vertices.size() + d.indices.size()
    }
}

pub(super) struct GpuSheetLight {
    pub light: Arc<SheetLight>,
    /// The sheet it is on.
    pub scene: Arc<SheetScene>,
    /// When it was first drawn.
    pub from: Option<f64>,
    pub around: GpuDrawing,
    pub gold: GpuDrawing,
    pub glow: wgpu::Buffer,
}

impl GpuSheetLight {
    /// Copies a light to the graphics card.
    pub fn new(device: &wgpu::Device, light: &Arc<SheetLight>, scene: &Arc<SheetScene>, from: Option<f64>) -> Self {
        Self {
            from,
            around: GpuDrawing::new(device, &light.around),
            gold: GpuDrawing::new(device, &light.gold),
            glow: buffer(device, &light.glow, VERTEX),
            light: light.clone(),
            scene: scene.clone(),
        }
    }
}
