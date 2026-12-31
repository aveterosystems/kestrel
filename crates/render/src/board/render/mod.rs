//! Draws a board from straight above.
//!
//! - `upload`: copies scenes, lights and results to the graphics card
//! - `settle`: lets changes come softly
//! - `frame`, `seen` and `order`: what one picture is made of, and which layer lies over which
//! - `globals`: the numbers the programs read
//! - `passes` and `painted`: the drawing itself, plain and lit, and of results
//! - `pieces`: what has changed since the scene was made
//! - `names`: names of nets, pads and parts
//! - `outlines`: what is selected; `faults`: what something is wrong with
//! - `laying`: copper that is being laid
//! - `shading`: the room that things ask a track to leave
//! - `tints`: copper in the colours of its nets
//! - `ratsnest`: the connections still to route
//! - `trace`: the line round a whole net

mod faults;
mod frame;
mod globals;
mod laying;
mod names;
mod order;
mod outlines;
mod painted;
mod passes;
mod pieces;
mod ratsnest;
mod seen;
mod settle;
mod shading;
mod tints;
mod trace;
mod upload;

use std::ops::Range;

use ecad_model::Point;

use crate::{
    board::{Scene, View},
    flat::{
        Flat,
        flags::{Flagged, Sight},
        marks,
        palette::LAYERS,
    },
    gpu::{Stream, begin},
};
use faults::Striped;
use frame::{Frame, Pass};
use names::Names;
use outlines::Marked;
use pieces::{Room, pieces};
use ratsnest::GpuRatsnest;
pub(crate) use seen::Draws;
use shading::GpuShading;
use tints::Tinted;
use trace::GpuTrace;
use upload::GpuLight;
pub(crate) use upload::GpuPainting;
pub use upload::GpuScene;

/// Interface pixels to the millimetre from which on the stripes on things can be told apart.
const STRIPES_READ: f64 = 34.0;

/// Draws views of a scene. It remembers the last one so that changes can settle softly, so keep one
/// for each canvas, and give each `draw` a `submit` of its own.
pub struct Renderer {
    flat: Flat,
    names: Names,
    /// For each piece of a patch.
    rooms: [Room; 2],
    /// Outlines, which stay between frames, and the globals that move them.
    still: Stream,
    still_globals: (wgpu::Buffer, wgpu::BindGroup),
    lit_bind: wgpu::BindGroup,
    marked: Option<Marked>,
    light: Option<GpuLight>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    /// How strongly anything is lit or selected, which findings step back for.
    chosen_by: f32,
    tinted: Option<Tinted>,
    ratsnest: Option<GpuRatsnest>,
    /// How strongly the connections still to route show, so they can come and go softly.
    ratsnest_by: f32,
    flagged: Flagged,
    faults: Stream,
    striped: Option<Striped>,
    shading: Option<GpuShading>,
    trace: Option<GpuTrace>,
    painting: Option<GpuPainting>,
    /// How strongly the painting shows, so it can come and go softly.
    painted_by: f32,
    /// The globals of each painted layer.
    painted: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    /// How strongly the items and the filled areas of each layer show.
    levels: Vec<[f32; 2]>,
    last: Option<f64>,
}

impl Renderer {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let flat = Flat::new(device, queue, format);
        Self {
            names: Names::new(device),
            rooms: [Room::new(device, &flat), Room::new(device, &flat)],
            still: Stream::new(device),
            still_globals: flat.own_globals(device),
            lit_bind: flat.bind(device, &flat.lit_globals, &flat.no_field),
            flat,
            marked: None,
            light: None,
            lit_by: 0.0,
            chosen_by: 0.0,
            tinted: None,
            ratsnest: None,
            ratsnest_by: 0.0,
            flagged: Flagged::default(),
            faults: Stream::new(device),
            striped: None,
            shading: None,
            trace: None,
            painting: None,
            painted_by: 0.0,
            painted: vec![],
            levels: vec![[0.0; 2]; LAYERS],
            last: None,
        }
    }

    /// Bytes of its own pictures on the graphics card. They grow with the canvas.
    pub fn bytes(&self) -> u64 {
        self.flat.bytes()
    }

    /// Draws a view over the whole of `target`. Returns true while something moves and another frame is due.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: [u32; 2],
        gpu: &GpuScene,
        view: &View,
    ) -> bool {
        if size.contains(&0) {
            return false;
        }
        let scene = &*gpu.scene;
        let busy = self.settle(device, queue, scene, view);
        self.flat.net_table.write(queue, view.net_colours.as_ref());
        self.find_tinted(scene, view);
        self.find_trace(device, scene, view);
        let frame = Frame::new(self, scene, view, size);
        let passes = frame.passes();
        self.write_ratsnest(device, queue, scene, view);
        let sight = Sight {
            drawing: std::ptr::from_ref(scene) as usize,
            origin: scene.origin,
            ratio: view.pixel_ratio,
            camera: view.camera,
            close: STRIPES_READ,
        };
        self.flagged.write(device, &view.flags, sight);
        self.write_faults(device, queue, scene, view, sight.is_from_afar());
        self.write_outlines(device, queue, scene, view);
        self.write_names(device, queue, gpu, view, size);
        self.write_numbers(device, queue, scene, view, size, &frame, &passes);
        for (i, pass) in passes.iter().enumerate() {
            self.draw_masks(encoder, gpu, view, &frame, pass);
            let load = if i == 0 {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            };
            let mut on = begin(encoder, target, load);
            self.flat.lay(&mut on, i);
            if matches!(pass, Pass::Painted) {
                self.draw_painted(&mut on, &frame.painted);
            }
            if matches!(pass, Pass::Shading) {
                self.draw_shading(&mut on);
            }
            if matches!(pass, Pass::Trace) {
                self.draw_trace(&mut on);
            }
            let is_base = |pass: &Pass| matches!(pass, Pass::Base(_));
            let last_base = is_base(pass) && !passes[i + 1..].iter().any(is_base);
            if last_base {
                self.draw_all_marks(&mut on, gpu, view, &frame, |s| 0..s.spans);
            }
            if i + 1 == passes.len() {
                self.draw_over(&mut on, gpu, view, &frame);
            }
        }
        busy
    }

    /// Lays out the names in view, and the marks in progress.
    fn write_names(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, gpu: &GpuScene, view: &View, size: [u32; 2]) {
        let hidden = view.patch.as_ref().map(|p| &p.patch.hidden);
        self.names
            .write(device, queue, &self.flat, gpu, view, size, Point::ZERO, hidden);
        for (room, piece) in self.rooms.iter_mut().zip(pieces(view)) {
            room.names
                .write(device, queue, &self.flat, piece.gpu, view, size, piece.moved, None);
        }
        let mut inks = vec![];
        let now = view.patch.as_ref().map_or(&gpu.scene.board, |p| &p.patch.board);
        laying::draw(now, gpu.scene.origin, view, &mut inks);
        marks::draw(&view.marks, &view.camera, view.pixel_ratio, gpu.scene.origin, &mut inks);
        self.flat.moving.write(device, queue, &inks);
    }

    #[allow(clippy::too_many_arguments)]
    fn write_numbers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        view: &View,
        size: [u32; 2],
        frame: &Frame,
        passes: &[Pass],
    ) {
        let globals = self.globals(scene, view, size, frame);
        self.flat.make_room(device, size, frame.masks());
        self.flat.write_globals(queue, &self.flat.globals, &globals);
        self.write_shading(device, queue, &globals, view, size);
        self.write_trace(queue, &globals, view, size);
        let still = self.moved(&globals, view, scene.origin + view.moved, size);
        self.flat.write_globals(queue, &self.still_globals.0, &still);
        for (room, piece) in self.rooms.iter().zip(pieces(view)) {
            let own = self.moved(&globals, view, piece.origin(), size);
            self.flat.write_globals(queue, &room.globals, &own);
        }
        let composites = passes
            .iter()
            .map(|p| self.composite(p, &scene.board, view, &globals, frame));
        self.flat.write_composites(queue, &composites.collect::<Vec<_>>());
        self.write_painted(device, queue, &globals, scene, view, &frame.painted);
        let lit = self.lit_globals(&globals, &scene.board, view, frame);
        self.flat.write_globals(queue, &self.flat.lit_globals, &lit);
    }

    /// The layers of one pass as plain strength, four to a mask.
    fn draw_masks(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, view: &View, frame: &Frame, pass: &Pass) {
        let (masks, tints) = (&self.flat.masks.views, &self.flat.masks.tints);
        let programs = &self.flat.pipelines;
        match pass {
            Pass::Base(share) => {
                let layers = &frame.base[share.places.clone()];
                for (four, mask) in layers.chunks(4).zip(masks) {
                    self.base_pass(encoder, gpu, view, mask, four, &programs.plain);
                }
                for (&place, tint) in share.tinted.iter().zip(tints) {
                    self.base_pass(encoder, gpu, view, tint, &layers[place..=place], &programs.tint);
                }
            }
            Pass::Lit(share) => {
                // The glow has the place before the first layer.
                let layer = |place: usize| frame.lit[share.places.start + place - 1];
                for (at, mask) in (0..share.places.len()).step_by(4).zip(masks) {
                    let glow = share.places.start + at == 0;
                    let four = at + usize::from(glow)..(at + 4).min(share.places.len());
                    let layers: Vec<_> = four.map(layer).collect();
                    self.lit_pass(encoder, gpu, mask, frame, &layers, glow);
                }
                for (&place, tint) in share.tinted.iter().zip(tints) {
                    self.lit_tint_pass(encoder, gpu, tint, frame, layer(place));
                }
            }
            Pass::Painted => self.paint_masks(encoder, gpu, frame),
            Pass::Shading => self.mask_shading(encoder, gpu, frame),
            Pass::Trace => self.mask_trace(encoder),
        }
    }

    /// What lies over all layers: holes, connections still to route, outlines, names and marks in progress.
    fn draw_over(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, view: &View, frame: &Frame) {
        self.draw_all_marks(pass, gpu, view, frame, |s| s.spans..s.marks.len() as u32);
        self.flat.draw_inks(pass, &self.faults);
        self.draw_ratsnest(pass);
        pass.set_bind_group(0, &self.still_globals.1, &[]);
        self.flat.draw_inks(pass, &self.still);
        for (room, _) in self.rooms.iter().zip(pieces(view)) {
            pass.set_bind_group(0, &room.bind, &[]);
            room.names.draw(pass, &self.flat);
        }
        pass.set_bind_group(0, &self.flat.bind, &[]);
        self.names.draw(pass, &self.flat);
        self.flagged.draw(pass, &self.flat);
        // Copper that is being laid keeps its colours while the rest steps back.
        pass.set_bind_group(0, &self.lit_bind, &[]);
        self.flat.draw_inks(pass, &self.flat.moving);
        pass.set_bind_group(0, &self.flat.bind, &[]);
    }

    /// Marks of the scene and of what has changed. `wanted` says which of a scene's marks those are.
    fn draw_all_marks(
        &self,
        pass: &mut wgpu::RenderPass,
        gpu: &GpuScene,
        view: &View,
        frame: &Frame,
        wanted: impl Fn(&Scene) -> Range<u32>,
    ) {
        let hidden = view.patch.as_ref().map(|p| &p.patch.hidden);
        self.draw_marks(pass, gpu, &frame.seen, hidden, wanted(&gpu.scene));
        for ((room, piece), seen) in self.rooms.iter().zip(pieces(view)).zip(&frame.pieces) {
            pass.set_bind_group(0, &room.bind, &[]);
            self.draw_marks(pass, piece.gpu, seen, None, wanted(&piece.gpu.scene));
        }
        pass.set_bind_group(0, &self.flat.bind, &[]);
    }
}
