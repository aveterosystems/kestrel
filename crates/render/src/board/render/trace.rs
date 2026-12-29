//! The line round whole nets, on every layer that shows.

use std::sync::Arc;

use ecad_model::*;

use super::Renderer;
use crate::{
    board::{Item, Patch, Scene, Shading, View, items::solids},
    flat::{globals::Globals, prims::Class},
    gpu::{begin_clear, buffer},
    serial::Serial,
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;

/// The copper of some nets on the graphics card, with globals for its own middle.
pub(super) struct GpuTrace {
    made_from: MadeFrom,
    copper: Shading,
    prims: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    globals: (wgpu::Buffer, wgpu::BindGroup),
}

/// The nets, the layers that show, the scene and what has changed since that was made.
type MadeFrom = (Vec<NetId>, LayerSet, Serial, Option<Arc<Patch>>);

fn is_same(a: &MadeFrom, b: &MadeFrom) -> bool {
    (&a.0, a.1, a.2) == (&b.0, b.1, b.2) && a.3.as_ref().map(Arc::as_ptr) == b.3.as_ref().map(Arc::as_ptr)
}

impl Renderer {
    /// Finds the copper anew when the nets, the board or the layers are others.
    pub(super) fn find_trace(&mut self, device: &wgpu::Device, scene: &Scene, view: &View) {
        let nets: Vec<_> = view
            .traced
            .iter()
            .copied()
            .filter(|&net| self.can_trace(net, view))
            .collect();
        if nets.is_empty() {
            self.trace = None;
            return;
        }
        let layers = (0..scene.board.layers.len().min(128) as u8).map(LayerId);
        let shown: LayerSet = layers.filter(|&l| view.shows(&scene.board, l)).collect();
        let patch = view.patch.as_ref().map(|p| p.patch.clone());
        let from = (nets, shown, scene.serial, patch);
        if self.trace.as_ref().is_some_and(|on| is_same(&on.made_from, &from)) {
            return;
        }
        let board = from.3.as_ref().map_or(&scene.board, |p| &p.board);
        let copper = copper_of(board, &from.0, shown).flat_map(|item| solids(board, item));
        let copper = Shading::of(Class::Pad, scene.origin, copper.map(|solid| (solid, 0.0)));
        self.trace = Some(GpuTrace {
            prims: buffer(device, &copper.prims, VERTEX),
            vertices: buffer(device, &copper.vertices, VERTEX),
            indices: buffer(device, &copper.indices, wgpu::BufferUsages::INDEX),
            globals: self.flat.own_globals(device),
            copper,
            made_from: from,
        });
    }

    /// Light that is still on its way has not come to all of its net yet.
    fn can_trace(&self, net: NetId, view: &View) -> bool {
        let is_lit = self.light.as_ref().is_some_and(|on| on.light.nets.contains(&net));
        net != NetId::NONE && (!is_lit || self.front(view) >= 1.0)
    }

    /// Whether all that is lit has a line round it, which takes the place of its glow.
    pub(super) fn is_light_traced(&self) -> bool {
        let traced = self.trace.as_ref().map_or(&[][..], |on| &on.made_from.0);
        let light = self.light.as_ref().map(|on| &on.light.nets);
        light.is_some_and(|nets| !nets.is_empty() && nets.iter().all(|net| traced.contains(net)))
    }

    pub(super) fn write_trace(&self, queue: &wgpu::Queue, base: &Globals, view: &View, size: [u32; 2]) {
        if let Some(on) = &self.trace {
            let own = self.moved(base, view, on.copper.origin, size);
            self.flat.write_globals(queue, &on.globals.0, &own);
        }
    }

    /// The copper with the line round it in one channel, and without that line in another.
    pub(super) fn mask_trace(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(on) = &self.trace else { return };
        let mut pass = begin_clear(encoder, &self.flat.masks.views[0]);
        let solids = &self.flat.pipelines.trace;
        pass.set_bind_group(0, &on.globals.1, &[]);
        pass.set_pipeline(&solids.areas);
        pass.set_vertex_buffer(0, on.vertices.slice(..));
        pass.set_index_buffer(on.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..on.copper.indices.len() as u32, 0, 0..1);
        pass.set_pipeline(&solids.prims);
        pass.set_vertex_buffer(0, on.prims.slice(..));
        pass.draw(0..4, 0..on.copper.prims.len() as u32);
    }

    /// Lays that mask over what is there.
    pub(super) fn draw_trace(&self, pass: &mut wgpu::RenderPass) {
        pass.set_bind_group(0, &self.flat.bind, &[]);
        pass.set_pipeline(&self.flat.pipelines.tracing);
        pass.set_bind_group(1, &self.flat.masks.bind, &[0]);
        pass.draw(0..3, 0..1);
    }
}

/// The tracks, vias and pads of some nets that are on any of some layers. Areas are left out, as a line round all of a
/// ground plane would only be in the way.
fn copper_of<'a>(board: &'a Board, nets: &'a [NetId], shown: LayerSet) -> impl Iterator<Item = Item> + 'a {
    let is_seen = move |layers: LayerSet| layers.0 & shown.0 != 0;
    let tracks = (0..).zip(board.tracks.iter());
    let tracks = tracks.filter(move |(_, t)| nets.contains(&t.net) && shown.contains(t.layer));
    let vias = (0..).zip(board.vias.iter());
    let vias = vias.filter(move |(_, v)| nets.contains(&v.net) && is_seen(v.pads));
    let pads = (0..).zip(board.footprints.iter()).flat_map(move |(part, f)| {
        let own = (0..)
            .zip(&f.pads)
            .filter(move |(_, p)| nets.contains(&p.net) && is_seen(p.layers));
        own.map(move |(pad, _)| Item::Pad(part, pad))
    });
    let tracks = tracks.map(|(i, _)| Item::Track(i));
    tracks.chain(vias.map(|(i, _)| Item::Via(i))).chain(pads)
}
