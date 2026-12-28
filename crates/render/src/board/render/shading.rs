//! The room that things ask a track to leave, over what is below the active layer and under its copper.

use std::sync::Arc;

use super::{Renderer, frame::Frame, upload::GpuScene};
use crate::{
    board::{Shade, Shading, View},
    flat::{globals::Globals, palette::BOARD},
    gpu::{begin, buffer},
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;

/// A [`Shading`] on the graphics card, with globals for its own middle.
pub(super) struct GpuShading {
    room: Arc<Shading>,
    prims: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    globals: (wgpu::Buffer, wgpu::BindGroup),
}

impl Renderer {
    /// Copies what is new to the graphics card. The pointer and the zoom only change the numbers.
    pub(super) fn write_shading(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        base: &Globals,
        view: &View,
        size: [u32; 2],
    ) {
        let Some(shade) = &view.shading else {
            self.shading = None;
            return;
        };
        if self
            .shading
            .as_ref()
            .is_none_or(|on| !Arc::ptr_eq(&on.room, &shade.room))
        {
            self.shading = Some(GpuShading {
                prims: buffer(device, &shade.room.prims, VERTEX),
                vertices: buffer(device, &shade.room.vertices, VERTEX),
                indices: buffer(device, &shade.room.indices, wgpu::BufferUsages::INDEX),
                globals: self.flat.own_globals(device),
                room: shade.room.clone(),
            });
        }
        if let Some(on) = &self.shading {
            let own = self.moved(base, view, shade.room.origin, size);
            self.flat.write_globals(queue, &on.globals.0, &own);
        }
    }

    /// The board in one channel, the room in another and the room without its rim in a third.
    pub(super) fn mask_shading(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame) {
        let Some(on) = &self.shading else { return };
        let board = frame.base.first().filter(|(layer, _)| *layer == BOARD);
        // Without an outline, everything counts as board.
        let all = wgpu::Color {
            r: if board.is_some() { 0.0 } else { 1.0 },
            ..wgpu::Color::TRANSPARENT
        };
        let mut pass = begin(encoder, &self.flat.masks.views[0], wgpu::LoadOp::Clear(all));
        if let Some(own) = board.and_then(|(_, draws)| draws.first()) {
            pass.set_bind_group(0, &self.flat.bind, &[]);
            self.draw_layer(&mut pass, gpu, own, &self.flat.pipelines.plain);
        }
        let solids = &self.flat.pipelines.shade;
        pass.set_bind_group(0, &on.globals.1, &[]);
        pass.set_pipeline(&solids.areas);
        pass.set_vertex_buffer(0, on.vertices.slice(..));
        pass.set_index_buffer(on.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..on.room.indices.len() as u32, 0, 0..1);
        pass.set_pipeline(&solids.prims);
        pass.set_vertex_buffer(0, on.prims.slice(..));
        pass.draw(0..4, 0..on.room.prims.len() as u32);
    }

    /// Lays that mask over what is there.
    pub(super) fn draw_shading(&self, pass: &mut wgpu::RenderPass) {
        pass.set_bind_group(0, &self.flat.bind, &[]);
        pass.set_pipeline(&self.flat.pipelines.shading);
        pass.set_bind_group(1, &self.flat.masks.bind, &[0]);
        pass.draw(0..3, 0..1);
    }
}

/// Where it is strongest in pixels from the middle of the picture, how far it reaches, and how strong it is.
pub(super) fn numbers(view: &View) -> [f32; 4] {
    let Some(Shade { near, strength, .. }) = &view.shading else {
        return [0.0; 4];
    };
    let Some((at, reach)) = near else {
        return [0.0, 0.0, 0.0, *strength];
    };
    let camera = &view.camera;
    let off = |at: i64, centre: f64| ((at as f64 - centre) * camera.scale) as f32;
    [
        off(at.x, camera.centre[0]),
        off(at.y, camera.centre[1]),
        *reach,
        *strength,
    ]
}
