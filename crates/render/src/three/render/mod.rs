//! Draws a board and its parts in 3D.
//!
//! Copper, mask, printing and holes are first drawn as plain cover into channels of a picture, each at its own
//! height as the camera sees it, from the same buffers as the 2D canvas. One pass then draws the board's faces,
//! which read those channels, with parts, barrels and the cut, and a last one puts the result on the target.
//!
//! - `upload`: copies scenes and lights to the graphics card
//! - `settle`: lets changes come softly
//! - `standing` and `choose`: the parts as they stand, and which to draw in how much detail
//! - `heights`: how high parts stand, for their soft shadows
//! - `boxes`: the room each part takes up, for what is written over it
//! - `marks`: what is selected or hovered
//! - `slots`: the numbers each thing in a channel goes by
//! - `room`: pictures as large as the canvas
//! - `cover`: draws into the channels and the rows along the cut
//! - `results`: pictures of results, one for each face that shows some
//! - `veils`: a field over the board, and which way something radiates
//! - `body`: the main pass
//! - `finish`: outlines of what is picked out, and the last pass
//! - `layouts`, `recipe` and `pipelines`: the programs, and what is bound to them

mod body;
mod boxes;
mod choose;
mod cover;
mod finish;
mod heights;
mod layouts;
mod marks;
mod pipelines;
mod recipe;
mod results;
mod room;
mod settle;
mod slots;
mod standing;
mod upload;
mod veils;

use bytemuck::bytes_of;

use crate::{
    board::render::GpuPainting,
    gpu::{Stream, array_view, buffer, picture, uniform},
    three::{
        frame::{Frame, Globals, Plan, Rows},
        scene::Hole,
        view::{Quality, View},
    },
};
use finish::Last;
use heights::Heights;
use layouts::Layouts;
use marks::Marked;
use pipelines::Pipelines;
#[cfg(test)]
pub(crate) use pipelines::SHADER;
use results::Results;
use room::{CutRows, Room};
use slots::Slots;
use standing::Standing;
pub(super) use standing::block_place;
use upload::GpuLight;
pub use upload::GpuScene;
use veils::GpuVeils;

/// Places along the cut.
const ALONG: u32 = 8192;
/// How solid parts are while a net is lit.
const GHOST: f32 = 0.28;
/// The same over results, whose colours have to stay what their scale says.
const FAINT: f32 = 0.14;
/// How solid parts are that are not placed. They are there to be seen, so more than those that a net shines through.
const UNPLACED: f32 = 0.55;

/// Draws views of a scene. It remembers the last one so that changes can settle softly, so keep one
/// for each canvas, and give each `draw` a `submit` of its own.
pub struct Renderer {
    encode: bool,
    pipelines: Pipelines,
    layouts: Layouts,
    sampler: wgpu::Sampler,
    /// For the picture, and for the rows along the cut.
    globals: [wgpu::Buffer; 2],
    binds: [wgpu::BindGroup; 2],
    slots: Slots,
    last: wgpu::Buffer,
    /// Corners of a barrel, two for each side.
    around: wgpu::Buffer,
    blank: wgpu::TextureView,
    room: Option<Room>,
    rows: Option<CutRows>,
    heights: Option<Heights>,
    faces: Stream,
    /// Holes in view, and those along the cut.
    in_view: Stream,
    near_cut: Stream,
    standing: Standing,
    instances: Stream,
    /// How solid parts are.
    parts: f32,
    marks: Stream,
    marked: Option<Marked>,
    light: Option<GpuLight>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    painting: Option<GpuPainting>,
    painted_by: f32,
    results: Option<Results>,
    no_results: wgpu::BindGroup,
    veils: Option<GpuVeils>,
    clock: Option<f64>,
}

impl Renderer {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layouts = Layouts::new(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let globals = [0; 2].map(|_| uniform(device, size_of::<Globals>() as u64));
        let blank = picture(device, queue, [1, 1, 1], &[0]);
        let no_field = array_view(&blank);
        Self {
            encode: format.remove_srgb_suffix() == format,
            pipelines: Pipelines::new(device, &layouts, format),
            slots: Slots::new(device, &layouts),
            last: uniform(device, size_of::<Last>() as u64),
            around: buffer(device, &body::around(), wgpu::BufferUsages::INDEX),
            blank: blank.create_view(&Default::default()),
            room: None,
            rows: None,
            heights: None,
            faces: Stream::new(device),
            in_view: Stream::new(device),
            near_cut: Stream::new(device),
            standing: Standing::default(),
            instances: Stream::new(device),
            parts: 1.0,
            marks: Stream::new(device),
            marked: None,
            light: None,
            lit_by: 0.0,
            painting: None,
            painted_by: 0.0,
            results: None,
            no_results: layouts.bind_results(device, &blank),
            veils: None,
            clock: None,
            binds: [0, 1].map(|i| layouts.bind_globals(device, &globals[i], &sampler, &no_field)),
            layouts,
            sampler,
            globals,
        }
    }

    /// Bytes of its own pictures on the graphics card. They grow with the canvas.
    pub fn bytes(&self) -> u64 {
        let heights = self.heights.as_ref().map_or(0, Heights::bytes);
        let rows = self.rows.as_ref().map_or(0, CutRows::bytes);
        let room = self.room.as_ref().map_or(0, Room::bytes);
        heights + rows + room + self.results.as_ref().map_or(0, Results::bytes)
    }

    /// Draws a view over the whole of `target`, or nothing at all where a board has nothing on it. Returns true while something moves and another frame is due.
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
        let has_nothing = gpu.scene.flat.bounds.is_empty();
        if size.contains(&0) || has_nothing {
            return false;
        }
        let busy = self.settle(device, queue, &gpu.scene, view);
        let share = share(view);
        let inner = size.map(|s| s.div_ceil(share));
        self.stand(gpu);
        self.write_veils(device, view);
        let mut frame = Frame::new(&gpu.scene, view, inner, share, self.standing.reach);
        self.write_marks(device, queue, &gpu.scene, view);
        let chosen = self.choose(&frame, view);
        self.instances.write(device, queue, &chosen.instances);
        self.write_heights(device, queue, encoder, gpu, view, &mut frame);
        self.set_strengths(&mut frame, view);

        let light = self.light.as_ref().map(|l| l.light.clone());
        let painting = self.painting.as_ref().map(|p| p.painting.clone());
        let plan = frame.plan(light.as_deref(), painting.as_deref());
        let along = ALONG.min(device.limits().max_texture_dimension_2d);
        let rows = frame.rows(along, light.as_deref());
        if let Some(rows) = &rows {
            frame.globals.rows = rows.globals.rows;
        }
        let places = self.write_slots(device, queue, &plan, rows.as_ref(), &frame);
        if let Some(rows) = &rows {
            self.make_rows(device, rows);
        }
        let picked = !view.selected.is_empty() || view.hovered.is_some();
        self.make_room(device, inner, plan.channels.div_ceil(4).max(1) as u32, picked);
        self.make_results(device, inner, &plan, frame.pulled());
        self.write_frame(device, queue, &gpu.scene.holes, &frame, &plan, rows.as_ref());
        self.write_last(queue, view, inner, share, picked);

        if let Some(rows) = &rows {
            self.draw_rows(encoder, gpu, &frame, rows, plan.jobs.len());
        }
        self.draw_channels(encoder, gpu, &frame, &plan);
        self.draw_results(encoder, &plan, places.results);
        self.draw_body(encoder, gpu, view, &frame, &plan, &chosen, places.tubes);
        if picked {
            self.draw_picked(encoder, view, &chosen, &places);
        }
        self.draw_last(encoder, target, view);
        busy
    }

    /// Sets how strongly shadows, light and results show at the moment.
    fn set_strengths(&self, frame: &mut Frame, view: &View) {
        // Shadows go as the parts that throw them do, a little sooner, as nobody could see the last of them.
        let shade = if view.quality == Quality::Low || !frame.whole {
            0.0
        } else {
            ((self.parts - GHOST) / (1.0 - GHOST)).max(0.0)
        };
        let shown = self.lit_by.max(self.painted_by);
        frame.globals.more = [frame.globals.more[0], shade, self.front(view), shown];
        let contour = self.painting.as_ref().map_or(0.0, |p| p.painting.contour);
        frame.globals.paint = [self.lit_by, self.painted_by, contour, frame.globals.paint[3]];
        if let Some(light) = &self.light {
            frame.globals.field = light.field(view.camera.centre).unwrap_or(frame.globals.field);
        }
    }

    fn write_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        holes: &[Hole],
        frame: &Frame,
        plan: &Plan,
        rows: Option<&Rows>,
    ) {
        self.faces.write(device, queue, &plan.faces);
        self.in_view.write(device, queue, &frame.holes(holes));
        if let Some(light) = &mut self.light {
            light.shown.write(device, queue, &frame.holes(&light.holes));
        }
        queue.write_buffer(&self.globals[0], 0, bytes_of(&frame.globals));
        if let Some(rows) = rows {
            queue.write_buffer(&self.globals[1], 0, bytes_of(&rows.globals));
            self.near_cut.write(device, queue, &rows.holes);
        }
    }

    /// The bindings for the picture or for the rows along the cut, with the distances of what is lit.
    fn globals_bind(&self, which: usize) -> &wgpu::BindGroup {
        self.light.as_ref().map_or(&self.binds[which], |l| &l.binds[which])
    }
}

/// Low quality draws fewer pixels where the screen has some to spare: one for this many to a side.
fn share(view: &View) -> u32 {
    if view.quality == Quality::Low && view.pixel_ratio >= 1.5 {
        2
    } else {
        1
    }
}
