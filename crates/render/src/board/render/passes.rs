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
    flat::{Solids, seen::Seen},
    gpu::begin_clear,
};

const U32: wgpu::IndexFormat = wgpu::IndexFormat::Uint32;

impl Renderer {
    /// Some layers in one picture: up to four for `plain`, each in a channel of its own, or one in the colours of nets.
    pub(super) fn base_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        target: &wgpu::TextureView,
        layers: &[(usize, Vec<Draws>)],
        solids: &Solids,
    ) {
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, &self.flat.bind, &[]);
        for own in layers.iter().filter_map(|l| l.1.first()) {
            self.draw_layer(&mut pass, gpu, own, solids);
        }
        for (i, piece) in pieces(view).enumerate() {
            pass.set_bind_group(0, &self.rooms[i].bind, &[]);
            for own in layers.iter().filter_map(|l| l.1.get(i + 1)) {
                self.draw_layer(&mut pass, piece.gpu, own, solids);
            }
        }
    }

    pub(super) fn draw_layer(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, draws: &Draws, solids: &Solids) {
        pass.set_pipeline(&solids.areas);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), U32);
        for run in &draws.corners {
            pass.draw_indexed(run.clone(), 0, 0..1);
        }
        pass.set_pipeline(&solids.prims);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for run in &draws.prims {
            pass.draw(0..4, run.clone());
        }
    }

    /// Four channels of what is lit, those of `layers`. The glow of every layer goes first if it is wanted.
    pub(super) fn lit_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        target: &wgpu::TextureView,
        frame: &Frame,
        layers: &[usize],
        glow: bool,
    ) {
        let Some(light) = &self.light else { return };
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, &light.bind, &[]);
        self.draw_lit(&mut pass, gpu, light, frame, layers, &self.flat.pipelines.lit);
        if glow {
            pass.set_pipeline(&self.flat.pipelines.glow);
            pass.set_vertex_buffer(0, light.prims.slice(..));
            for run in light.light.runs.iter().filter(|r| r.1 & frame.shown != 0) {
                pass.draw(0..4, run.2.clone());
            }
        }
    }

    /// A lit layer in the colours of its nets.
    pub(super) fn lit_tint_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        target: &wgpu::TextureView,
        frame: &Frame,
        layer: usize,
    ) {
        let Some(light) = &self.light else { return };
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, &light.bind, &[]);
        self.draw_lit(&mut pass, gpu, light, frame, &[layer], &self.flat.pipelines.lit_tint);
    }

    fn draw_lit(
        &self,
        pass: &mut wgpu::RenderPass,
        gpu: &GpuScene,
        light: &GpuLight,
        frame: &Frame,
        layers: &[usize],
        solids: &Solids,
    ) {
        let detail = frame.detail;
        let fills = || {
            let all = light.light.fills(&gpu.scene);
            all.filter(|f| layers.contains(&(f.layer.0 as usize)))
        };
        pass.set_pipeline(&solids.areas);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), U32);
        for f in fills() {
            pass.draw_indexed(f.mesh[detail].clone(), 0, 0..1);
        }
        pass.set_vertex_buffer(0, light.vertices.slice(..));
        pass.set_index_buffer(light.indices.slice(..), U32);
        let odd = light.light.odd.iter().filter(|r| r.1 & frame.shown != 0);
        for run in odd.filter(|r| layers.contains(&r.0)) {
            pass.draw_indexed(run.2.clone(), 0, 0..1);
        }
        pass.set_pipeline(&solids.prims);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for f in fills() {
            pass.draw(0..4, f.edges[detail].clone());
        }
        pass.set_vertex_buffer(0, light.prims.slice(..));
        let runs = light.light.runs.iter().filter(|r| r.1 & frame.shown != 0);
        for run in runs.filter(|r| layers.contains(&r.0)) {
            pass.draw(0..4, run.2.clone());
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
