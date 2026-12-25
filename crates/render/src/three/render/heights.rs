//! How high parts stand above each side of the board, which gives their soft shadows.
//!
//! It is a picture seen from straight above for each side, and that halved again and again.

use ecad_model::*;

use super::{
    Renderer,
    pipelines::HEIGHT,
    slots::{Slots, place},
    standing::Instance,
    upload::GpuScene,
};
use crate::{
    board,
    gpu::{array_view, begin_clear, bind, buffer, layer_view, picture},
    serial::Serial,
    three::{
        frame::{Frame, Globals, Slot},
        view::View,
    },
};

/// Texels along the longer side, and how often it is halved.
const LONG: u32 = 2048;
const HALVES: u32 = 8;
/// Millimetres around the board.
const EDGE: f64 = 4.0;

pub(super) struct Heights {
    /// The parts it shows, and whether plain blocks are among them.
    key: ((Serial, usize), bool),
    grid: Grid,
    pub view: wgpu::TextureView,
}

/// Where the picture lies on the board, in millimetres.
struct Grid {
    min: [f64; 2],
    wide: [f64; 2],
    /// In texels.
    size: [u32; 2],
}

impl Grid {
    fn new(scene: &board::Scene) -> Self {
        let (r, o) = (scene.outline, scene.origin);
        let min = [r.min.x - o.x, r.min.y - o.y].map(|v| to_mm(v) - EDGE);
        let wide = [r.max.x - r.min.x, r.max.y - r.min.y].map(|v| to_mm(v) + 2.0 * EDGE);
        let texel = (wide[0].max(wide[1]) / LONG as f64).max(0.04);
        let size = wide.map(|w| {
            let texels = (w / texel).ceil() as u32;
            texels.next_multiple_of(1 << (HALVES - 1)).max(1 << HALVES)
        });
        Self { min, wide, size }
    }

    /// As the programs take it: where it starts, and how much of it one millimetre is.
    fn globals(&self) -> [f32; 4] {
        let ([x, y], [w, h]) = (self.min, self.wide.map(|w| w as f32));
        [x as f32, y as f32, 1.0 / w, 1.0 / h]
    }
}

impl Heights {
    /// How much of the card's memory it takes.
    pub fn bytes(&self) -> u64 {
        // Two sides of two bytes for each texel, and all the halves together are a third as much again.
        self.grid.size[0] as u64 * self.grid.size[1] as u64 * 2 * 2 * 4 / 3
    }
}

impl Renderer {
    /// Draws them anew when other parts stand on the board, and tells the frame where they are.
    pub(super) fn write_heights(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        frame: &mut Frame,
    ) {
        let key = (self.standing.key, view.blocks);
        let heights = match self.heights.take().filter(|h| h.key == key) {
            Some(heights) => heights,
            None => {
                self.room = None;
                let grid = Grid::new(&gpu.scene.flat);
                // It is drawn with globals of its own, long before the frame's are written.
                let [top, bottom] = gpu.scene.stack.faces().map(|v| v as f32);
                let globals = Globals {
                    map: grid.globals(),
                    lift: [0.0; 4],
                    faces: [top, bottom, frame.globals.faces[2], frame.globals.faces[3]],
                    ..frame.globals
                };
                let texture = texture(device, grid.size, HALVES);
                self.draw_heights(device, queue, encoder, view, &globals, &texture);
                Heights {
                    key,
                    grid,
                    view: array_view(&texture),
                }
            }
        };
        frame.globals.map = heights.grid.globals();
        frame.globals.more[0] = (heights.grid.wide[0] / heights.grid.size[0] as f64) as f32;
        self.heights = Some(heights);
    }

    fn draw_heights(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View,
        globals: &Globals,
        to: &wgpu::Texture,
    ) {
        let own = buffer(device, &[*globals], wgpu::BufferUsages::UNIFORM);
        let field = array_view(&picture(device, queue, [1, 1, 1], &[0]));
        let own = self.layouts.bind_globals(device, &own, &self.sampler, &field);
        let side = |z| Slot {
            z,
            ..Default::default()
        };
        let slots = Slots::fixed(device, &self.layouts, &[side(1.0), side(-1.0)]);
        let all: Vec<Instance> = self.standing.all.iter().map(|s| s.instance).collect();
        let instances = buffer(device, &all, wgpu::BufferUsages::VERTEX);
        for layer in 0..2 {
            {
                let mut pass = begin_clear(encoder, &layer_view(to, layer, 0));
                pass.set_pipeline(&self.pipelines.tall);
                pass.set_bind_group(0, &own, &[]);
                pass.set_bind_group(1, &slots.bind, &place(layer as usize));
                pass.set_vertex_buffer(1, instances.slice(..));
                self.draw_standing(&mut pass, view);
            }
            for level in 1..HALVES {
                let from = layer_view(to, layer, level - 1);
                let from = [(4, wgpu::BindingResource::TextureView(&from))];
                let mut pass = begin_clear(encoder, &layer_view(to, layer, level));
                pass.set_pipeline(&self.pipelines.halve);
                pass.set_bind_group(0, &own, &[]);
                pass.set_bind_group(1, &bind(device, &self.layouts.halve, from), &[]);
                pass.draw(0..3, 0..1);
            }
        }
    }

    /// All parts, with little detail.
    fn draw_standing(&self, pass: &mut wgpu::RenderPass, view: &View) {
        let mut first = 0;
        for group in self.standing.all.chunk_by(|a, b| a.group == b.group) {
            let run = first..first + group.len() as u32;
            first = run.end;
            if group[0].block && !view.blocks {
                continue;
            }
            let shape = &group[0].shape;
            pass.set_vertex_buffer(0, shape.corners.slice(..));
            pass.set_index_buffer(shape.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(shape.shape.levels[2][0].clone(), 0, run);
        }
    }
}

/// For a board that has none yet.
pub(super) fn empty(device: &wgpu::Device) -> wgpu::TextureView {
    array_view(&texture(device, [1, 1], 1))
}

fn texture(device: &wgpu::Device, size: [u32; 2], levels: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("heights"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 2,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HEIGHT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
