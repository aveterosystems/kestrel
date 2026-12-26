//! Draws a schematic sheet. Nothing on it is see-through, so it goes straight onto the picture in order.
//! Only the glow of lit wires is made in a mask first, where overlaps do not add up.
//!
//! - `upload`: copies sheets and their lights to the graphics card
//! - `globals`: the numbers the programs read
//! - `outlines`: what is selected or under the pointer

mod globals;
mod outlines;
mod upload;

use std::{ops::Range, sync::Arc};

use super::{
    SheetLight, SheetScene, SheetView,
    letters::{WIDE, packed},
    steps::{Drawing, Hidden},
};
use crate::{
    flat::{Flat, composite::Composite, flags::Flagged, globals::Globals, marks, seen::Seen},
    gpu::{begin_clear, bind, numbers},
    settle::{self, Settle},
};
use globals::globals;
use outlines::outlines;
pub use upload::GpuSheet;
use upload::{GpuDrawing, GpuSheetLight};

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
        self.write(device, queue, scene, view, size, front);
        self.draw_glow(encoder);

        let all = Hidden::default();
        let mut pass = begin_clear(encoder, target);
        self.flat.lay(&mut pass, 0);
        self.steps(&mut pass, &scene.drawing, &gpu.drawing, &scene.hidden, &seen);
        self.steps(&mut pass, &scene.over, &gpu.over, &all, &seen);
        if let Some(lit) = &self.lit {
            self.flat.lay(&mut pass, 1);
            pass.set_bind_group(0, &self.lit_bind, &[]);
            self.steps(&mut pass, &lit.light.around, &lit.around, &all, &seen);
            self.steps(&mut pass, &lit.light.gold, &lit.gold, &all, &seen);
        }
        pass.set_bind_group(0, &self.flat.bind, &[]);
        self.flagged.draw(&mut pass, &self.flat);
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
        size: [u32; 2],
        front: f32,
    ) {
        let mut inks = vec![];
        outlines(scene, view, &mut inks);
        marks::draw(&view.marks, &view.camera, view.pixel_ratio, scene.origin, &mut inks);
        let drawing = std::ptr::from_ref(scene) as usize;
        self.flagged
            .write(device, &view.flags, drawing, scene.origin, view.pixel_ratio);
        self.flat.moving.write(device, queue, &inks);
        self.flat.make_room(device, size, [usize::from(self.lit.is_some()), 0]);

        let mut globals = globals(scene, view, size);
        let t = &view.theme;
        let colours = [t.ground, t.error, t.warning];
        let flags = self.flagged.colours(
            colours,
            &scene.page,
            &view.camera,
            view.pixel_ratio,
            1.0 - 0.55 * self.lit_by,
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
            halo: 3.5 * view.pixel_ratio,
            ..globals
        };
        self.flat.write_globals(queue, &self.flat.lit_globals, &lit);
        let [r, g, b, _] = view.theme.ground;
        let veil = [r, g, b, 0.45 * (front * 3.0).min(1.0) * self.lit_by];
        let [r, g, b, _] = view.theme.gold;
        let glow = Composite::over(veil, &[[r, g, b, 0.25 * self.lit_by]]);
        self.flat.write_composites(queue, &[ground, glow]);
    }

    fn draw_glow(&self, encoder: &mut wgpu::CommandEncoder) {
        let (Some(lit), Some(mask)) = (&self.lit, self.flat.masks.views.first()) else {
            return;
        };
        let mut pass = begin_clear(encoder, mask);
        pass.set_bind_group(0, &self.lit_bind, &[]);
        pass.set_pipeline(&self.flat.pipelines.glow);
        pass.set_vertex_buffer(0, lit.glow.slice(..));
        pass.draw(0..4, 0..lit.light.glow.len() as u32);
    }

    /// Everything of a drawing that is in view, in order. Runs of solids that follow each other go in one draw.
    fn steps(&self, pass: &mut wgpu::RenderPass, d: &Drawing, gpu: &GpuDrawing, hidden: &Hidden, seen: &Seen) {
        pass.set_bind_group(1, &self.outlines, &[]);
        let mut waiting = 0..0;
        let flush = |pass: &mut wgpu::RenderPass, run: &Range<u32>| {
            for shown in hidden.shown(run.clone()) {
                pass.set_pipeline(&self.flat.pipelines.page);
                pass.set_vertex_buffer(0, gpu.inks.slice(..));
                pass.draw(0..4, shown);
            }
        };
        for s in d.steps.iter().filter(|s| seen.sees(s.min, s.max, s.size)) {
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
