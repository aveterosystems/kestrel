//! Draws a board from straight above.
//!
//! - `upload`: copies scenes, lights and results to the graphics card
//! - `settle`: lets changes come softly
//! - `frame`, `seen` and `order`: what one picture is made of, and which layer lies over which
//! - `globals`: the numbers the programs read
//! - `passes` and `painted`: the drawing itself, plain and lit, and of results
//! - `outlines`: what is selected
//! - `ratsnest`: the connections still to route

mod frame;
mod globals;
mod order;
mod outlines;
mod painted;
mod passes;
mod ratsnest;
mod seen;
mod settle;
mod upload;

use crate::{
    board::{Scene, View},
    flat::{Flat, composite::BATCH, flags::Flagged, marks, palette::LAYERS, seen::Seen},
    gpu::{Stream, begin},
};
use frame::{Frame, Pass};
use outlines::Marked;
use ratsnest::GpuRatsnest;
pub(crate) use seen::Draws;
use upload::GpuLight;
pub(crate) use upload::GpuPainting;
pub use upload::GpuScene;

/// Draws views of a scene. It remembers the last one so that changes can settle softly, so keep one
/// for each canvas, and give each `draw` a `submit` of its own.
pub struct Renderer {
    flat: Flat,
    letters: Stream,
    /// The picture of letters it was last bound to.
    letters_bind: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    /// Outlines, which stay between frames.
    still: Stream,
    marked: Option<Marked>,
    light: Option<GpuLight>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    ratsnest: Option<GpuRatsnest>,
    /// How strongly the connections still to route show, so they can come and go softly.
    ratsnest_by: f32,
    flagged: Flagged,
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
        Self {
            flat: Flat::new(device, queue, format),
            letters: Stream::new(device),
            letters_bind: None,
            still: Stream::new(device),
            marked: None,
            light: None,
            lit_by: 0.0,
            ratsnest: None,
            ratsnest_by: 0.0,
            flagged: Flagged::default(),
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
        let frame = Frame::new(self, scene, view, size);
        let passes = frame.passes();
        self.write_ratsnest(device, queue, scene, view);
        let drawing = std::ptr::from_ref(scene) as usize;
        self.flagged
            .write(device, &view.flags, drawing, scene.origin, view.pixel_ratio);
        self.write_outlines(device, queue, scene, view);
        self.write_names(device, queue, gpu, view, size);
        self.write_numbers(device, queue, scene, view, size, &frame, &passes);
        for (i, pass) in passes.iter().enumerate() {
            self.draw_masks(encoder, gpu, &frame, pass);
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
            let last_base = matches!(pass, Pass::Base(_)) && !matches!(passes.get(i + 1), Some(Pass::Base(_)));
            if last_base {
                self.draw_marks(&mut on, gpu, &frame.seen, 0..scene.spans);
            }
            if i + 1 == passes.len() {
                self.draw_over(&mut on, gpu, view, &frame.seen);
            }
        }
        busy
    }

    /// Lays out the names in view, and the marks in progress.
    fn write_names(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, gpu: &GpuScene, view: &View, size: [u32; 2]) {
        let scene = &*gpu.scene;
        let (mut letters, mut inks) = (vec![], vec![]);
        scene.labels.frame(scene, view, size, &mut letters, &mut inks);
        marks::draw(&view.marks, &view.camera, view.pixel_ratio, scene.origin, &mut inks);
        self.letters.write(device, queue, &letters);
        self.flat.moving.write(device, queue, &inks);
        if self.letters_bind.as_ref().is_none_or(|b| b.0 != gpu.letters) {
            let bind = self.flat.bind_letters(device, &gpu.letters);
            self.letters_bind = Some((gpu.letters.clone(), bind));
        }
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
        let composites = passes.iter().map(|p| self.composite(p, view, &globals, frame));
        self.flat.write_composites(queue, &composites.collect::<Vec<_>>());
        self.write_painted(device, queue, &globals, scene, view, &frame.painted);
        if self.light.is_some() {
            let lit = self.lit_globals(&globals, view, frame);
            self.flat.write_globals(queue, &self.flat.lit_globals, &lit);
        }
    }

    /// The layers of one pass as plain strength, four to a mask.
    fn draw_masks(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame, pass: &Pass) {
        let masks = &self.flat.masks.views;
        match *pass {
            Pass::Base(first) => {
                let end = frame.base.len().min(first + BATCH);
                for (four, mask) in frame.base[first..end].chunks(4).zip(masks) {
                    self.base_pass(encoder, gpu, mask, four);
                }
            }
            Pass::Lit(first) => {
                let Some(light) = &self.light else { return };
                let end = frame.lit_channels().min(first + BATCH);
                for (at, mask) in (first..end).step_by(4).zip(masks) {
                    self.lit_pass(encoder, gpu, light, mask, frame, at);
                }
            }
            Pass::Painted => self.paint_masks(encoder, gpu, frame),
        }
    }

    /// What lies over all layers: holes, connections still to route, outlines, names and marks in progress.
    fn draw_over(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, view: &View, seen: &Seen) {
        let scene = &gpu.scene;
        self.draw_marks(pass, gpu, seen, scene.spans..scene.marks.len() as u32);
        self.draw_ratsnest(pass, view);
        self.flat.draw_inks(pass, &self.still);
        if let Some((_, bind)) = self.letters_bind.as_ref().filter(|_| self.letters.len > 0) {
            pass.set_pipeline(&self.flat.pipelines.letter);
            pass.set_bind_group(1, bind, &[]);
            pass.set_vertex_buffer(0, self.letters.buffer.slice(..));
            pass.draw(0..4, 0..self.letters.len);
        }
        self.flagged.draw(pass, &self.flat);
        self.flat.draw_inks(pass, &self.flat.moving);
    }
}
