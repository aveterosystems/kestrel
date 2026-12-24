//! Draws a schematic sheet. Nothing on it is see-through, so it goes straight onto the picture in order.
//! Only the glow of lit wires is made in a mask first, where overlaps do not add up.

use std::{ops::Range, sync::Arc};

use bytemuck::{Zeroable, bytes_of};
use ecad_model::*;
use ecad_nets::Item;

use super::{
    BATCH, Globals, Palette, Renderer, SETTLE, SHEET_STRIDE, Sheet, TRAVEL, TooLarge, begin, buffer, marks, set_grid,
};
use crate::{
    geometry::Solid,
    scene::{Class, Ink, PALETTE, Prim},
    sheet::{Drawing, Shade, SheetLight, SheetScene, SheetView},
};

/// A scene copied to the graphics card.
pub struct GpuSheet {
    pub scene: Arc<SheetScene>,
    drawing: GpuDrawing,
}

struct GpuDrawing {
    inks: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

impl GpuDrawing {
    fn new(device: &wgpu::Device, d: &Drawing) -> Self {
        Self {
            inks: buffer(device, &d.inks, wgpu::BufferUsages::VERTEX),
            vertices: buffer(device, &d.vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer(device, &d.indices, wgpu::BufferUsages::INDEX),
        }
    }
}

impl GpuSheet {
    /// Can run on a background thread.
    pub fn new(device: &wgpu::Device, scene: Arc<SheetScene>) -> Result<Self, TooLarge> {
        let d = &scene.drawing;
        let limit = device.limits().max_buffer_size;
        let sizes = [
            size_of_val(&*d.inks),
            size_of_val(&*d.vertices),
            size_of_val(&*d.indices),
        ];
        if let Some(bytes) = sizes.into_iter().map(|b| b as u64).find(|&b| b > limit) {
            return Err(TooLarge { bytes, limit });
        }
        Ok(Self {
            drawing: GpuDrawing::new(device, d),
            scene,
        })
    }

    /// Bytes it takes on the graphics card.
    pub fn bytes(&self) -> u64 {
        let d = &self.drawing;
        d.inks.size() + d.vertices.size() + d.indices.size()
    }
}

struct Lit {
    light: Arc<SheetLight>,
    /// The sheet it is on.
    scene: Arc<SheetScene>,
    /// When it was first drawn.
    from: Option<f64>,
    around: GpuDrawing,
    gold: GpuDrawing,
    glow: wgpu::Buffer,
}

/// Draws views of a sheet, as [`Renderer`] does of a board. Keep one for each canvas,
/// and give each `draw` a `submit` of its own.
pub struct SheetRenderer {
    base: Renderer,
    lit_bind: wgpu::BindGroup,
    lit: Option<Lit>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    last: Option<f64>,
}

impl SheetRenderer {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let base = Renderer::new(device, queue, format);
        let field = base.blank.texture().create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let lit_bind = Renderer::bind_globals(device, &base.globals_layout, &base.lit_globals, &field, &base.sampler);
        Self {
            base,
            lit_bind,
            lit: None,
            lit_by: 0.0,
            last: None,
        }
    }

    /// Bytes of its own pictures on the graphics card. They grow with the canvas.
    pub fn bytes(&self) -> u64 {
        self.base.bytes()
    }

    /// Moves the light on by the time since the last frame, and says how far it has come, from 0 to 1.
    fn settle(&mut self, device: &wgpu::Device, scene: &Arc<SheetScene>, view: &SheetView) -> (f32, bool) {
        // What was lit on another sheet has no place on this one.
        if self.lit.as_ref().is_some_and(|l| !Arc::ptr_eq(&l.scene, scene)) {
            self.lit = None;
            self.lit_by = if view.light.is_some() { self.lit_by } else { 0.0 };
        }
        let step = match (self.last, view.time) {
            (Some(a), Some(b)) => (1.0 - (-(b - a).max(0.0) / SETTLE).exp()) as f32,
            _ => 1.0,
        };
        self.last = view.time;
        let to = if view.light.is_some() { 1.0 } else { 0.0 };
        self.lit_by += (to - self.lit_by) * step;
        if (self.lit_by - to).abs() < 0.004 {
            self.lit_by = to;
        }
        if self.lit_by == 0.0 {
            self.lit = None;
        }
        let new = |l: &&Arc<SheetLight>| self.lit.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l));
        if let Some(light) = view.light.as_ref().filter(new) {
            self.lit = Some(Lit {
                from: view.time,
                around: GpuDrawing::new(device, &light.around),
                gold: GpuDrawing::new(device, &light.gold),
                glow: buffer(device, &light.glow, wgpu::BufferUsages::VERTEX),
                light: light.clone(),
                scene: scene.clone(),
            });
        }
        let front = match (self.lit.as_ref().and_then(|l| l.from), view.time) {
            (Some(a), Some(b)) => ((b - a) / TRAVEL).clamp(0.0, 1.0) as f32,
            _ => 1.0,
        };
        (front, self.lit_by != to || self.lit.is_some() && front < 1.0)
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
        let seen = Seen::new(scene, view, size);
        let globals = self.globals(scene, view, size);
        queue.write_buffer(&self.base.globals, 0, bytes_of(&globals));
        let mut inks = vec![];
        outlines(scene, view, &mut inks);
        marks(&view.marks, view.pixel_ratio, scene.origin, &mut inks);
        self.base.moving.write(device, queue, &inks);
        self.base.make_room(device, size, usize::from(self.lit.is_some()));

        let mut sheets = [Sheet::zeroed(); 2];
        sheets[0].under = view.theme.ground;
        set_grid(
            &mut sheets[0],
            view.grid,
            &view.camera,
            view.pixel_ratio,
            view.theme.grid,
        );
        if let Some(lit) = &self.lit {
            let [r, g, b, _] = view.theme.ground;
            sheets[1].under = [r, g, b, 0.45 * (front * 3.0).min(1.0) * self.lit_by];
            sheets[1].counts[0] = 1;
            let [r, g, b, _] = view.theme.gold;
            sheets[1].colours = [[0.0; 4]; BATCH];
            sheets[1].colours[0] = [r, g, b, 0.25 * self.lit_by];
            let mut globals = globals;
            globals.front = front;
            globals.fade = self.lit_by;
            globals.halo = 3.5 * view.pixel_ratio;
            queue.write_buffer(&self.base.lit_globals, 0, bytes_of(&globals));
            if let Some(mask) = self.base.masks.views.first() {
                let mut pass = begin(encoder, mask, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
                pass.set_bind_group(0, &self.lit_bind, &[]);
                pass.set_pipeline(&self.base.glow);
                pass.set_vertex_buffer(0, lit.glow.slice(..));
                pass.draw(0..4, 0..lit.light.glow.len() as u32);
            }
        }
        for (i, s) in sheets.iter().enumerate() {
            queue.write_buffer(&self.base.sheets, i as u64 * SHEET_STRIDE, bytes_of(s));
        }

        let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        self.lay(&mut pass, 0);
        self.steps(&mut pass, &scene.drawing, &gpu.drawing, &seen);
        if let Some(lit) = &self.lit {
            self.lay(&mut pass, 1);
            pass.set_bind_group(0, &self.lit_bind, &[]);
            self.steps(&mut pass, &lit.light.around, &lit.around, &seen);
            self.steps(&mut pass, &lit.light.gold, &lit.gold, &seen);
        }
        pass.set_bind_group(0, &self.base.bind, &[]);
        self.base.draw_inks(&mut pass, &self.base.moving);
        busy
    }

    /// The ground with its grid, or the veil and glow over what is not lit.
    fn lay(&self, pass: &mut wgpu::RenderPass, which: u64) {
        pass.set_bind_group(0, &self.base.bind, &[]);
        if let Some(bind) = &self.base.masks.bind {
            pass.set_pipeline(&self.base.sheet);
            pass.set_bind_group(1, bind, &[(which * SHEET_STRIDE) as u32]);
            pass.draw(0..3, 0..1);
        }
    }

    fn steps(&self, pass: &mut wgpu::RenderPass, d: &Drawing, gpu: &GpuDrawing, seen: &Seen) {
        let mut waiting = 0..0;
        let flush = |pass: &mut wgpu::RenderPass, run: &Range<u32>| {
            if !run.is_empty() {
                pass.set_pipeline(&self.base.page);
                pass.set_vertex_buffer(0, gpu.inks.slice(..));
                pass.draw(0..4, run.clone());
            }
        };
        for s in d.steps.iter().filter(|s| seen.sees(s.min, s.max, s.size)) {
            if s.indices.is_empty() && s.inks.start == waiting.end {
                waiting.end = s.inks.end;
                continue;
            }
            flush(pass, &waiting);
            if !s.indices.is_empty() {
                pass.set_pipeline(&self.base.page_area);
                pass.set_vertex_buffer(0, gpu.vertices.slice(..));
                pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
                // The number of the copy says when the light gets here.
                pass.draw_indexed(s.indices.clone(), 0, s.far..s.far + 1);
            }
            waiting = s.inks.clone();
        }
        flush(pass, &waiting);
    }

    fn globals(&self, scene: &SheetScene, view: &SheetView, size: [u32; 2]) -> Globals {
        let c = &view.camera;
        let ratio = view.pixel_ratio;
        let at = [c.centre[0] - scene.origin.x as f64, c.centre[1] - scene.origin.y as f64].map(|v| v.clamp(-1e9, 1e9));
        // Half the thinnest each kind of line gets, in pixels. Letters may get fainter instead.
        let mut classes = [0.5; 8];
        classes[Class::Track as usize] = 0.55 * ratio;
        classes[Class::Graphic as usize] = 0.505 * ratio;
        classes[Class::Outline as usize] = 0.505 * ratio.max(1.0);
        Globals {
            half: [size[0] as f32 / 2.0, size[1] as f32 / 2.0],
            flip: 1.0,
            scale: c.scale as f32,
            centre: at.map(|v| v.floor() as i32),
            part: at.map(|v| (v - v.floor()) as f32),
            inset: 0.5,
            ratio,
            front: 1.0,
            fade: 1.0,
            linear: if self.base.linear { 1.0 } else { 0.0 },
            classes,
            palette: palette(view),
            ..Globals::zeroed()
        }
    }
}

fn palette(view: &SheetView) -> [[f32; 4]; PALETTE] {
    let t = &view.theme;
    let mut out = [t.ink; PALETTE];
    for (shade, colour) in [
        (Shade::Frame, t.frame),
        (Shade::Zone, t.zone),
        (Shade::Quiet, t.quiet),
        (Shade::Ink, t.ink),
        (Shade::Graphic, t.graphic),
        (Shade::Line, t.line),
        (Shade::Body, t.body),
        (Shade::Wire, t.wire),
        (Shade::Bus, t.bus),
        (Shade::Error, t.error),
        (Shade::Gold, t.gold),
    ] {
        out[shade as usize] = colour;
    }
    let [r, g, b, a] = t.action;
    for (shade, colour) in [
        (Palette::Ground, t.ground),
        (Palette::Gold, t.gold),
        (Palette::Error, t.error),
        (Palette::Action, t.action),
        (Palette::ActionFaint, [r, g, b, a * 0.1]),
        (Palette::Faint, t.quiet),
    ] {
        out[shade as usize] = colour;
    }
    out
}

/// Outlines of what is selected or under the pointer.
fn outlines(scene: &SheetScene, view: &SheetView, out: &mut Vec<Ink>) {
    let ratio = view.pixel_ratio;
    let mut around = |item: Item, colour: Palette, width: f32| {
        let thin = matches!(
            item,
            Item::Wire(_) | Item::Pin(..) | Item::BusEntry(_) | Item::Junction(_) | Item::Shape(_)
        );
        let solids: Vec<Solid> = if thin {
            let off = |s: &Solid| !matches!(s, Solid::Poly(_));
            scene.hits_of(item).iter().map(|h| h.1.clone()).filter(off).collect()
        } else {
            let area = scene.item_bounds(item);
            let whole = |area: Rect| Solid::Box {
                c: Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y)),
                half: (
                    (area.max.x - area.min.x) as f64 / 2.0 + 6e5,
                    (area.max.y - area.min.y) as f64 / 2.0 + 6e5,
                ),
                r: 3e5,
                angle: 0.0,
            };
            Some(area).filter(|a| !a.is_empty()).map(whole).into_iter().collect()
        };
        for s in &solids {
            out.extend(Prim::new(s, Class::Graphic, 0, scene.origin).map(|prim| Ink {
                prim,
                colour: colour as u32,
                grow: if thin { 3.0 * ratio } else { 0.0 },
                line: width * ratio,
                dash: 0.0,
            }));
        }
    };
    if let Some(h) = view.hovered.filter(|h| !view.selected.contains(h)) {
        around(h, Palette::Faint, 1.2);
    }
    view.selected.iter().for_each(|&s| around(s, Palette::Gold, 2.0));
}

/// The part of the sheet in view.
struct Seen {
    min: [i64; 2],
    max: [i64; 2],
    /// Things smaller than this have faded away.
    small: f32,
}

impl Seen {
    fn new(scene: &SheetScene, view: &SheetView, size: [u32; 2]) -> Self {
        // A few pixels more, for soft edges and lines drawn wider than they are.
        let slack = (4.0 * view.pixel_ratio.max(1.0) as f64 / view.camera.scale) as Nm;
        let r = view.camera.area(size).grown(slack);
        Self {
            min: [r.min.x - scene.origin.x, r.min.y - scene.origin.y],
            max: [r.max.x - scene.origin.x, r.max.y - scene.origin.y],
            small: 1.8 * view.pixel_ratio / view.camera.scale as f32,
        }
    }

    fn sees(&self, min: [i32; 2], max: [i32; 2], size: f32) -> bool {
        let away = (0..2).any(|i| i64::from(max[i]) < self.min[i] || i64::from(min[i]) > self.max[i]);
        !away && (size == 0.0 || size >= self.small)
    }
}
