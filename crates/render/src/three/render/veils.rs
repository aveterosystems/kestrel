//! What stands in the air round the board: the field over it and the doughnut something radiates in.

use std::sync::Arc;

use super::{Renderer, slots::place};
use crate::{
    gpu::buffer,
    three::{
        veil::{Mesh, Veils},
        view::View,
    },
};

/// Veils on the graphics card.
pub(super) struct GpuVeils {
    of: Arc<Veils>,
    sheet: Option<GpuMesh>,
    doughnut: Option<GpuMesh>,
}

struct GpuMesh {
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

impl GpuMesh {
    /// `None` if there is nothing to draw, or more than one buffer holds.
    fn new(device: &wgpu::Device, mesh: &Mesh) -> Option<Self> {
        let most = device.limits().max_buffer_size as usize;
        let fits = size_of_val(&mesh.corners[..]).max(size_of_val(&mesh.indices[..])) <= most;
        (fits && !mesh.indices.is_empty()).then(|| Self {
            corners: buffer(device, &mesh.corners, wgpu::BufferUsages::VERTEX),
            indices: buffer(device, &mesh.indices, wgpu::BufferUsages::INDEX),
            count: mesh.indices.len() as u32,
        })
    }

    fn draw(&self, pass: &mut wgpu::RenderPass, with: &wgpu::RenderPipeline) {
        pass.set_pipeline(with);
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, 0..1);
    }
}

impl Renderer {
    pub(super) fn write_veils(&mut self, device: &wgpu::Device, view: &View) {
        let Some(veils) = &view.veils else {
            self.veils = None;
            return;
        };
        if self.veils.as_ref().is_none_or(|v| !Arc::ptr_eq(&v.of, veils)) {
            self.veils = Some(GpuVeils {
                sheet: GpuMesh::new(device, &veils.sheet),
                doughnut: GpuMesh::new(device, &veils.doughnut),
                of: veils.clone(),
            });
        }
    }

    /// Over all that is solid, in the main pass.
    pub(super) fn draw_veils(&self, pass: &mut wgpu::RenderPass, main: &wgpu::BindGroup) {
        let Some(veils) = &self.veils else { return };
        pass.set_bind_group(1, main, &place(0));
        for (mesh, with) in [&veils.sheet, &veils.doughnut].into_iter().zip(&self.pipelines.veils) {
            if let Some(mesh) = mesh {
                mesh.draw(pass, with);
            }
        }
    }
}
