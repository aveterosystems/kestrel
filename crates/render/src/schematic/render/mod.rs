//! Draws a schematic sheet. Nothing on it is see-through, so it goes straight onto the picture in order. What is lit
//! goes over it once the rest is dimmed.
//!
//! - `upload`: copies sheets and their lights to the graphics card
//! - `globals`: the numbers the programs read
//! - `pictures`: pictures from files
//! - `outlines`: what is selected or under the pointer
//! - `waves`: the wavy lines under what is wrong

mod globals;
mod outlines;
mod pictures;
mod upload;
mod waves;

use std::{ops::Range, sync::Arc};

use super::{
    SheetLight, SheetScene, SheetView,
    letters::{WIDE, packed},
    steps::{Hidden, Step},
};
use crate::{
    flat::{
        Flat,
        composite::Composite,
        flags::{Flagged, Sight},
        globals::Globals,
        marks,
        seen::Seen,
    },
    gpu::{Stream, begin_clear, bind, numbers},
    settle::{self, Settle},
};
use globals::globals;
use outlines::{outlines, wires};
use pictures::Pictures;
pub use upload::GpuSheet;
use upload::{GpuDrawing, GpuSheetLight};
use waves::waves;

/// Interface pixels to the millimetre from which on the wavy lines of two pins beside each other are apart, and from
/// which on each place has a mark of its own.
const PINS_APART: f64 = 2.5;

/// How much of the sheet is left beside a lit net.
const REST: f32 = 0.26;

/// Draws views of a sheet, as [`Renderer`](crate::Renderer) does of a board. Keep one for each canvas,
/// and give each `draw` a `submit` of its own.
pub struct SheetRenderer {
    flat: Flat,
    lit_bind: wgpu::BindGroup,
    outlines: wgpu::BindGroup,
    lit: Option<GpuSheetLight>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    flagged: Flagged,
    /// The selected wires, in the colours of the sheet.
    selected: Stream,
    pictures: Pictures,
    last: Option<f64>,
}

impl SheetRenderer {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let flat = Flat::new(device, queue, format);
        let outlines = numbers(device, queue, WIDE, packed()).create_view(&Default::default());
        let outlines = [(0, wgpu::BindingResource::TextureView(&outlines))];
        Self {
            lit_bind: flat.bind(device, &flat.lit_globals, &flat.no_field),
            outlines: bind(device, &flat.layouts.outlines, outlines),
            flat,
            lit: None,
            lit_by: 0.0,
            flagged: Flagged::default(),
            selected: Stream::new(device),
            pictures: Pictures::new(device),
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
        gpu: &GpuSheet,
        view: &SheetView,
    ) -> bool {
        if size.contains(&0) {
            return false;
        }
        let (front, busy) = self.settle(device, &gpu.scene, view);
        let scene = &*gpu.scene;
        let seen = Seen::new(&view.camera, 1.0, view.pixel_ratio, scene.origin, size);
        self.write(device, queue, scene, view, (size, &seen), front);

        let all = Hidden::default();
        let mut pass = begin_clear(encoder, target);
        self.flat.lay(&mut pass, 0);
        let (under, over) = scene.drawing.steps.split_at(scene.drawing.under);
        self.steps(&mut pass, under, &gpu.drawing, &scene.hidden, &seen);
        self.pictures.draw(&mut pass, &self.flat);
        self.steps(&mut pass, over, &gpu.drawing, &scene.hidden, &seen);
        self.steps(&mut pass, &scene.over.steps, &gpu.over, &all, &seen);
        if let Some(lit) = &self.lit {
            self.flat.lay(&mut pass, 1);
            pass.set_bind_group(0, &self.lit_bind, &[]);
            self.steps(&mut pass, &lit.light.around.steps, &lit.around, &all, &seen);
            self.steps(&mut pass, &lit.light.gold.steps, &lit.gold, &all, &seen);
        }
        pass.set_bind_group(0, &self.flat.bind, &[]);
        self.flagged.draw(&mut pass, &self.flat);
        self.draw_selected(&mut pass);
        self.flat.draw_inks(&mut pass, &self.flat.moving);
        busy
    }

    /// Moves the light on by the time since the last frame. Gives how far it has come, from 0 to 1,
    /// and whether anything is still on its way.
    fn settle(&mut self, device: &wgpu::Device, scene: &Arc<SheetScene>, view: &SheetView) -> (f32, bool) {
        // What was lit on another sheet has no place on this one.
        if self.lit.as_ref().is_some_and(|l| !Arc::ptr_eq(&l.scene, scene)) {
            self.lit = None;
            self.lit_by = if view.light.is_some() { self.lit_by } else { 0.0 };
        }
        let mut settle = Settle::since(&mut self.last, view.time);
        settle.show(&mut self.lit_by, view.light.is_some());
        self.flagged.settle(&mut settle, &view.flags);
        if self.lit_by == 0.0 {
            self.lit = None;
        }
        let new = |l: &&Arc<SheetLight>| self.lit.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l));
        if let Some(light) = view.light.as_ref().filter(new) {
            self.lit = Some(GpuSheetLight::new(device, light, scene, view.time));
        }
        let front = settle::front(self.lit.as_ref().and_then(|l| l.from), view.time);
        (front, settle.busy || self.lit.is_some() && front < 1.0)
    }

    fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &SheetScene,
        view: &SheetView,
        (size, seen): ([u32; 2], &Seen),
        front: f32,
    ) {
        let mut inks = vec![];
        outlines(scene, view, &mut inks);
        self.selected.write(device, queue, &wires(scene, view));
        marks::draw(&view.marks, &view.camera, view.pixel_ratio, scene.origin, &mut inks);
        let sight = Sight {
            drawing: std::ptr::from_ref(scene) as usize,
            origin: scene.origin,
            ratio: view.pixel_ratio,
            camera: view.camera,
            close: PINS_APART,
        };
        self.flagged.write(device, &view.flags, sight);
        if !sight.is_from_afar() {
            waves(scene, view, seen, &mut inks);
        }
        self.flat.moving.write(device, queue, &inks);
        self.pictures.write(device, queue, &self.flat, scene);
        self.flat.make_room(device, size, [0, 0]);

        let mut globals = globals(scene, view, size);
        let t = &view.theme;
        let colours = [t.ground, t.error, t.warning];
        let flags = self.flagged.colours(
            colours,
            &scene.page,
            &view.camera,
            view.pixel_ratio,
            1.0 - (1.0 - REST) * self.lit_by,
        );
        for (place, colour) in flags {
            globals.palette[place as usize] = colour;
        }
        self.flat.write_globals(queue, &self.flat.globals, &globals);
        let mut ground = Composite::over(view.theme.ground, &[]);
        ground.set_grid(view.grid, &view.camera, view.pixel_ratio, view.theme.grid);
        if self.lit.is_none() {
            self.flat.write_composites(queue, &[ground]);
            return;
        }
        let lit = Globals {
            front,
            fade: self.lit_by,
            ..globals
        };
        self.flat.write_globals(queue, &self.flat.lit_globals, &lit);
        let [r, g, b, _] = view.theme.ground;
        let veil = [r, g, b, (1.0 - REST) * (front * 3.0).min(1.0) * self.lit_by];
        self.flat.write_composites(queue, &[ground, Composite::over(veil, &[])]);
    }

    fn draw_selected(&self, pass: &mut wgpu::RenderPass) {
        if self.selected.len > 0 {
            pass.set_bind_group(1, &self.outlines, &[]);
            pass.set_pipeline(&self.flat.pipelines.page);
            pass.set_vertex_buffer(0, self.selected.buffer.slice(..));
            pass.draw(0..4, 0..self.selected.len);
        }
    }

    /// What of some steps of a drawing is in view, in order. Runs of solids that follow each other go in one draw.
    fn steps(&self, pass: &mut wgpu::RenderPass, steps: &[Step], gpu: &GpuDrawing, hidden: &Hidden, seen: &Seen) {
        pass.set_bind_group(1, &self.outlines, &[]);
        let mut waiting = 0..0;
        let flush = |pass: &mut wgpu::RenderPass, run: &Range<u32>| {
            for shown in hidden.shown(run.clone()) {
                pass.set_pipeline(&self.flat.pipelines.page);
                pass.set_vertex_buffer(0, gpu.inks.slice(..));
                pass.draw(0..4, shown);
            }
        };
        for s in steps.iter().filter(|s| seen.sees(s.min, s.max, s.size)) {
            if s.indices.is_empty() && s.inks.start == waiting.end {
                waiting.end = s.inks.end;
                continue;
            }
            flush(pass, &waiting);
            if !s.indices.is_empty() && !hidden.has_area(&s.indices) {
                pass.set_pipeline(&self.flat.pipelines.page_area);
                pass.set_vertex_buffer(0, gpu.vertices.slice(..));
                pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
                // The number of the copy says when the light gets here.
                pass.draw_indexed(s.indices.clone(), 0, s.far..s.far + 1);
            }
            waiting = s.inks.clone();
        }
        flush(pass, &waiting);
    }
}
