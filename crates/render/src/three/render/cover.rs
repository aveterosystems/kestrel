//! Draws into the channels, and into the rows along the cut.

use std::{ops::Range, slice};

use super::{Renderer, pipelines::Pipelines, slots::place, upload::GpuLight, upload::GpuScene};
use crate::{
    board::{
        Light,
        render::{Draws, GpuPainting},
    },
    flat::{palette::LIT, seen::Seen},
    gpu::{Stream, begin_clear},
    three::frame::{Cover, Frame, Plan, Rows, Slot},
};
use ecad_model::*;

impl Renderer {
    /// Everything the faces of the board read, four channels to a picture.
    pub(super) fn draw_channels(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame, plan: &Plan) {
        let Some(room) = &self.room else { return };
        let painter = self.painter(gpu, frame, &frame.seen, &self.in_view);
        for (i, target) in room.channels.iter().enumerate().take(plan.channels.div_ceil(4)) {
            let mut pass = begin_clear(encoder, target);
            pass.set_bind_group(0, self.globals_bind(0), &[]);
            for (k, (_, slot, what)) in plan.jobs.iter().enumerate().filter(|(_, job)| job.0 == i) {
                let [w, h] = room.size(slot.coarse);
                pass.set_viewport(0.0, 0.0, w, h, 0.0, 1.0);
                pass.set_bind_group(1, &self.slots.bind, &place(k));
                what.iter().for_each(|what| painter.draw(&mut pass, slot, what));
            }
        }
    }

    /// `first` is the place of the first row's slot.
    pub(super) fn draw_rows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        frame: &Frame,
        rows: &Rows,
        first: usize,
    ) {
        let Some(target) = &self.rows else { return };
        let painter = self.painter(gpu, frame, &rows.seen, &self.near_cut);
        let mut pass = begin_clear(encoder, &target.view);
        pass.set_bind_group(0, self.globals_bind(1), &[]);
        for (k, (row, slot, what)) in rows.jobs.iter().enumerate() {
            pass.set_viewport(0.0, *row as f32, rows.along as f32, 1.0, 0.0, 1.0);
            pass.set_bind_group(1, &self.slots.bind, &place(first + k));
            what.iter().for_each(|what| painter.draw(&mut pass, slot, what));
        }
    }

    fn painter<'a>(&'a self, gpu: &'a GpuScene, frame: &Frame, seen: &'a Seen, holes: &'a Stream) -> Painter<'a> {
        Painter {
            pipelines: &self.pipelines,
            gpu,
            detail: frame.detail,
            seen,
            holes,
            light: self.light.as_ref(),
            painting: self.painting.as_ref(),
        }
    }
}

/// Draws one thing after the other into the channel or row that is bound.
struct Painter<'a> {
    pipelines: &'a Pipelines,
    gpu: &'a GpuScene,
    /// As in [`Frame::detail`].
    detail: [usize; 2],
    seen: &'a Seen,
    holes: &'a Stream,
    light: Option<&'a GpuLight>,
    painting: Option<&'a GpuPainting>,
}

/// Copper of some nets, and where it is on the graphics card.
struct Own<'a> {
    nets: &'a Light,
    prims: &'a wgpu::Buffer,
    vertices: &'a wgpu::Buffer,
    indices: &'a wgpu::Buffer,
}

impl Painter<'_> {
    fn draw(&self, pass: &mut wgpu::RenderPass, slot: &Slot, what: &Cover) {
        match *what {
            Cover::Layer(layer) => self.layer(pass, slot, layer),
            Cover::Holes => drill(pass, &self.pipelines.drill, self.holes),
            Cover::Bore => drill(pass, &self.pipelines.bore, self.holes),
            Cover::LitHoles => {
                if let Some(light) = self.light {
                    drill(pass, &self.pipelines.drill, &light.shown);
                }
            }
            Cover::Lit(layer, bit) => {
                let own = self.light.map(|l| Own {
                    nets: &l.light,
                    prims: &l.prims,
                    vertices: &l.vertices,
                    indices: &l.indices,
                });
                own.iter().for_each(|own| self.nets(pass, slot, own, layer, bit));
            }
            Cover::Painted(layer, bit) => {
                let own = self.painting.map(|p| Own {
                    nets: &p.painting.net,
                    prims: &p.prims,
                    vertices: &p.vertices,
                    indices: &p.indices,
                });
                own.iter().for_each(|own| self.nets(pass, slot, own, layer, bit));
            }
            Cover::Face => {
                pass.set_pipeline(&self.pipelines.outline);
                let all = 0..self.gpu.scene.face.1.len() as u32;
                areas(pass, &self.gpu.face, &self.gpu.face_indices, slice::from_ref(&all));
            }
        }
    }

    fn detail(&self, slot: &Slot) -> usize {
        self.detail[(slot.hard > 0.0) as usize]
    }

    fn layer(&self, pass: &mut wgpu::RenderPass, slot: &Slot, layer: usize) {
        let flat = &*self.gpu.flat;
        let Draws { prims, corners } = self.seen.layer(&self.gpu.scene.flat, layer, self.detail(slot), true);
        pass.set_pipeline(&self.pipelines.area);
        areas(pass, &flat.vertices, &flat.indices, &corners);
        pass.set_pipeline(&self.pipelines.cover);
        pass.set_vertex_buffer(0, flat.prims.slice(..));
        prims.iter().for_each(|r| pass.draw(0..4, r.clone()));
    }

    /// The copper of some nets on one layer, whose place from the top is given as a bit.
    fn nets(&self, pass: &mut wgpu::RenderPass, slot: &Slot, own: &Own, layer: LayerId, bit: u32) {
        let (scene, flat) = (&self.gpu.scene.flat, &*self.gpu.flat);
        let detail = self.detail(slot);
        let fills = || {
            let all = own.nets.fills.iter().map(|&f| &scene.fills[f]);
            all.filter(|f| f.layer == layer)
        };
        let shown = self.seen.areas(scene, layer.0 as usize, detail);
        pass.set_pipeline(&self.pipelines.lit_area);
        let meshes: Vec<_> = fills().flat_map(|f| both(&shown.corners, &f.mesh[detail])).collect();
        areas(pass, &flat.vertices, &flat.indices, &meshes);
        if !own.nets.indices.is_empty() {
            // shortcut: lit pads of odd shapes show on every layer, as on the 2D canvas
            let all = 0..own.nets.indices.len() as u32;
            areas(pass, own.vertices, own.indices, slice::from_ref(&all));
        }
        pass.set_pipeline(&self.pipelines.lit);
        pass.set_vertex_buffer(0, flat.prims.slice(..));
        for f in fills().filter(|_| slot.hard == 0.0) {
            let edges = both(&shown.prims, &f.edges[detail]);
            edges.into_iter().for_each(|r| pass.draw(0..4, r));
        }
        pass.set_vertex_buffer(0, own.prims.slice(..));
        let here = |r: &&(usize, u32, Range<u32>)| r.1 & bit != 0 && (r.0 == LIT || r.0 == layer.0 as usize);
        for run in own.nets.runs.iter().filter(here) {
            pass.draw(0..4, run.2.clone());
        }
    }
}

fn drill(pass: &mut wgpu::RenderPass, with: &wgpu::RenderPipeline, holes: &Stream) {
    pass.set_pipeline(with);
    pass.set_vertex_buffer(0, holes.buffer.slice(..));
    pass.draw(0..4, 0..holes.len);
}

fn areas(pass: &mut wgpu::RenderPass, vertices: &wgpu::Buffer, indices: &wgpu::Buffer, runs: &[Range<u32>]) {
    if !runs.is_empty() {
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        runs.iter().for_each(|r| pass.draw_indexed(r.clone(), 0, 0..1));
    }
}

/// What both the net and the view have. Runs go up, so only a few need a look.
fn both(all: &[Range<u32>], own: &Range<u32>) -> Vec<Range<u32>> {
    let first = all.partition_point(|r| r.end <= own.start);
    let part = all[first..].iter().take_while(|r| r.start < own.end);
    part.map(|r| r.start.max(own.start)..r.end.min(own.end)).collect()
}
