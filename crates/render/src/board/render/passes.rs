//! Draws layers into masks, plain and lit, and marks over them.

use std::ops::Range;

use super::{
    Renderer,
    frame::Frame,
    pieces::pieces,
    seen::Draws,
    upload::{GpuLight, GpuScene},
};
use crate::{
    board::{
        View,
        scene::{Hidden, without},
    },
    flat::{palette::LIT, seen::Seen},
    gpu::begin_clear,
};

const U32: wgpu::IndexFormat = wgpu::IndexFormat::Uint32;

impl Renderer {
    /// Up to four layers, each in a channel of its own.
    pub(super) fn base_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        target: &wgpu::TextureView,
        layers: &[(usize, Vec<Draws>)],
    ) {
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, &self.flat.bind, &[]);
        for own in layers.iter().filter_map(|l| l.1.first()) {
            self.draw_layer(&mut pass, gpu, own);
        }
        for (i, piece) in pieces(view).enumerate() {
            pass.set_bind_group(0, &self.rooms[i].bind, &[]);
            for own in layers.iter().filter_map(|l| l.1.get(i + 1)) {
                self.draw_layer(&mut pass, piece.gpu, own);
            }
        }
    }

    pub(super) fn draw_layer(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, draws: &Draws) {
        pass.set_pipeline(&self.flat.pipelines.area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), U32);
        for run in &draws.corners {
            pass.draw_indexed(run.clone(), 0, 0..1);
        }
        pass.set_pipeline(&self.flat.pipelines.mask);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for run in &draws.prims {
            pass.draw(0..4, run.clone());
        }
    }

    /// Four channels of what is lit, from channel `first` on. Channel 0 is the glow of every layer, the rest are layers.
    pub(super) fn lit_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        light: &GpuLight,
        target: &wgpu::TextureView,
        frame: &Frame,
        first: usize,
    ) {
        let detail = frame.detail;
        let layers = &frame.lit[first.saturating_sub(1)..(first + 3).min(frame.lit.len())];
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, &light.bind, &[]);
        let fills = || {
            let all = light.light.fills.iter().map(|&f| &gpu.scene.fills[f]);
            all.filter(|f| layers.contains(&(f.layer.0 as usize)))
        };
        pass.set_pipeline(&self.flat.pipelines.lit_area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), U32);
        for f in fills() {
            pass.draw_indexed(f.mesh[detail].clone(), 0, 0..1);
        }
        if layers.contains(&LIT) && !light.light.indices.is_empty() {
            // shortcut: lit pads of odd shapes ignore which copper layers show, give them runs of their own if that is ever noticed
            pass.set_vertex_buffer(0, light.vertices.slice(..));
            pass.set_index_buffer(light.indices.slice(..), U32);
            pass.draw_indexed(0..light.light.indices.len() as u32, 0, 0..1);
        }
        pass.set_pipeline(&self.flat.pipelines.lit);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for f in fills() {
            pass.draw(0..4, f.edges[detail].clone());
        }
        pass.set_vertex_buffer(0, light.prims.slice(..));
        let runs = || light.light.runs.iter().filter(|r| r.1 & frame.shown != 0);
        for run in runs().filter(|r| layers.contains(&r.0)) {
            pass.draw(0..4, run.2.clone());
        }
        if first == 0 {
            pass.set_pipeline(&self.flat.pipelines.glow);
            for run in runs() {
                pass.draw(0..4, run.2.clone());
            }
        }
    }

    /// The scene's own marks in view, from `wanted` alone.
    pub(super) fn draw_marks(
        &self,
        pass: &mut wgpu::RenderPass,
        gpu: &GpuScene,
        seen: &Seen,
        hidden: Option<&Hidden>,
        wanted: Range<u32>,
    ) {
        pass.set_pipeline(&self.flat.pipelines.ink);
        pass.set_vertex_buffer(0, gpu.marks.slice(..));
        let mut runs = vec![];
        seen.runs(&gpu.scene.mark_chunks, &mut runs);
        if let Some(hidden) = hidden {
            runs = without(&runs, &hidden.marks);
        }
        for r in runs {
            let r = r.start.max(wanted.start)..r.end.min(wanted.end);
            if !r.is_empty() {
                pass.draw(0..4, r);
            }
        }
    }
}
