//! Results over the copper: squares, each seen through a mask of what they belong to.

use ecad_model::*;

use super::{
    Renderer,
    frame::Frame,
    upload::{GpuPainting, GpuScene},
};
use crate::{
    board::{Scene, Through, View, layers::copper_mask, paint::Painted},
    flat::{
        globals::Globals,
        palette::{BOARD, LAYERS, LIT},
    },
    gpu::{begin_clear, uniform},
};

const U32: wgpu::IndexFormat = wgpu::IndexFormat::Uint32;

impl Renderer {
    /// Each painted layer has globals of its own.
    pub(super) fn write_painted(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        base: &Globals,
        scene: &Scene,
        view: &View,
        painted: &[Painted],
    ) {
        while self.painted.len() < painted.len() {
            let own = uniform(device, size_of::<Globals>() as u64);
            let bind = self.flat.bind(device, &own, &self.flat.no_field);
            self.painted.push((own, bind));
        }
        for (i, p) in painted.iter().enumerate() {
            let globals = self.painted_globals(base, scene, view, p, i);
            self.flat.write_globals(queue, &self.painted[i].0, &globals);
        }
    }

    /// The globals that put one painted layer's copper in its own channel and leave out all others.
    fn painted_globals(&self, base: &Globals, scene: &Scene, view: &View, p: &Painted, place: usize) -> Globals {
        let mut g = *base;
        g.front = 1.0;
        g.classes = [1.0; 8];
        g.layers = [[0.0; 4]; LAYERS];
        g.shown = copper_mask(&scene.board, [p.0].into_iter().collect());
        g.active_mask = g.shown;
        let mine = [(place % 4) as f32, 1.0, 1.0, 0.0];
        let layer = p.0.0 as usize;
        let strength = match p.1 {
            Through::Nets => {
                g.layers[layer] = mine;
                g.layers[LIT] = mine;
                if p.0 == view.active { 1.0 } else { self.levels[layer][0] }
            }
            Through::Copper => {
                g.layers[layer] = mine;
                0.9
            }
            Through::Board => {
                g.layers[BOARD] = mine;
                0.9
            }
        };
        let contour = self.painting.as_ref().map_or(0.0, |p| p.painting.contour);
        g.paint = [place as f32, strength * self.painted_by, contour, 0.0];
        g
    }

    /// The copper of every painted layer, each in a channel of its own.
    pub(super) fn paint_masks(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame) {
        let Some(on) = &self.painting else { return };
        for (k, four) in frame.painted.chunks(4).enumerate() {
            let mut pass = begin_clear(encoder, &self.flat.masks.views[k]);
            for ((l, through, _), own) in four.iter().zip(&self.painted[k * 4..]) {
                pass.set_bind_group(0, &own.1, &[]);
                let l = l.0 as usize;
                let from = match through {
                    Through::Nets => {
                        self.net_masks(&mut pass, gpu, on, l, frame.detail);
                        continue;
                    }
                    Through::Copper => l,
                    Through::Board => BOARD,
                };
                let draws = frame.seen.layer(&gpu.scene, from, frame.detail, true);
                self.draw_layer(&mut pass, gpu, &draws);
            }
        }
    }

    /// All copper of the painted nets on one layer.
    fn net_masks(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, on: &GpuPainting, layer: usize, detail: usize) {
        let net = &on.painting.net;
        let bit = copper_mask(&gpu.scene.board, [LayerId(layer as u8)].into_iter().collect());
        let fills = || {
            let all = net.fills.iter().map(|&f| &gpu.scene.fills[f]);
            all.filter(|f| f.layer.0 as usize == layer)
        };
        pass.set_pipeline(&self.flat.pipelines.lit_area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), U32);
        for f in fills() {
            pass.draw_indexed(f.mesh[detail].clone(), 0, 0..1);
        }
        // Pads of odd shapes come with every layer, but only have squares to show on their own.
        if !net.indices.is_empty() {
            pass.set_vertex_buffer(0, on.vertices.slice(..));
            pass.set_index_buffer(on.indices.slice(..), U32);
            pass.draw_indexed(0..net.indices.len() as u32, 0, 0..1);
        }
        pass.set_pipeline(&self.flat.pipelines.lit);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for f in fills() {
            pass.draw(0..4, f.edges[detail].clone());
        }
        pass.set_vertex_buffer(0, on.prims.slice(..));
        let mine = |r: usize, copper: u32| (r == layer || r == LIT) && copper & bit != 0;
        for run in net.runs.iter().filter(|r| mine(r.0, r.1)) {
            pass.draw(0..4, run.2.clone());
        }
    }

    /// The squares themselves, once their masks are drawn. The masks must be bound.
    pub(super) fn draw_painted(&self, pass: &mut wgpu::RenderPass, painted: &[Painted]) {
        let Some(p) = &self.painting else { return };
        pass.set_pipeline(&self.flat.pipelines.paint);
        pass.set_vertex_buffer(0, p.tiles.slice(..));
        for (one, own) in painted.iter().zip(&self.painted) {
            pass.set_bind_group(0, &own.1, &[]);
            pass.draw(0..4, one.2.clone());
        }
        pass.set_bind_group(0, &self.flat.bind, &[]);
    }
}
