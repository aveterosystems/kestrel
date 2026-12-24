//! The graphics card's side: buffers, pipelines and what to draw for a frame.
//!
//! Each layer is first drawn as plain strength into one channel of a mask picture, where overlaps keep
//! the strongest value. One pass then puts all the layers together in their colours, lowest first.

pub(crate) mod sheet;

use std::{collections::BTreeSet, fmt, num::NonZeroU64, ops::Range, sync::Arc};

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use ecad_model::*;
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use crate::{
    geometry::{self, Solid},
    labels::Letter,
    light::Light,
    mesh::{self, Local, Vertex, local},
    paint::{Painted, Painting, RAMP, Through, Tile},
    pick::solids,
    scene::{
        BOARD, Chunk, Class, Ink, Item, LAYERS, LIT, PALETTE, Palette, Prim, Scene, THROUGH, VIAS, copper_mask,
        is_copper, is_edge,
    },
    view::{Camera, Colour, Grid, LayerMode, Mark, Tone, View},
};

const MASK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Layers put together in one pass: four mask pictures of four channels.
const BATCH: usize = 16;
/// Enough batches for every layer there can be, and every copper layer lit as well.
const SHEETS: usize = 16;
const SHEET_STRIDE: u64 = 512;
/// Seconds the light takes to reach the far end, and for layers to settle after a change.
const TRAVEL: f64 = 0.62;
const SETTLE: f64 = 0.055;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    half: [f32; 2],
    flip: f32,
    scale: f32,
    centre: [i32; 2],
    part: [f32; 2],
    inset: f32,
    ratio: f32,
    shown: u32,
    active_mask: u32,
    others: f32,
    front: f32,
    field_scale: f32,
    halo: f32,
    field_from: [f32; 2],
    linear: f32,
    fade: f32,
    classes: [f32; 8],
    layers: [[f32; 4]; LAYERS],
    palette: [Colour; PALETTE],
    paint: [f32; 4],
    ramp: [Colour; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Sheet {
    under: Colour,
    grid_colour: Colour,
    grid: [f32; 4],
    grid_at: [f32; 4],
    board: Colour,
    counts: [u32; 4],
    colours: [Colour; BATCH],
}

/// The board needs a larger buffer than this graphics card allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge {
    pub bytes: u64,
    pub limit: u64,
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "This drawing needs {} MB in one piece on the graphics card, which allows {} MB.",
            self.bytes >> 20,
            self.limit >> 20
        )
    }
}

impl std::error::Error for TooLarge {}

/// A scene copied to the graphics card.
pub struct GpuScene {
    pub scene: Arc<Scene>,
    pub(crate) prims: wgpu::Buffer,
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) indices: wgpu::Buffer,
    marks: wgpu::Buffer,
    letters: wgpu::TextureView,
}

pub(crate) fn buffer<T: Pod>(device: &wgpu::Device, data: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer_init(&BufferInitDescriptor {
        label: None,
        // An empty buffer cannot be bound.
        contents: if data.is_empty() { &[0; 64] } else { cast_slice(data) },
        usage,
    })
}

pub(crate) fn picture(device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 3], data: &[u8]) -> wgpu::Texture {
    let desc = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    device.create_texture_with_data(queue, &desc, TextureDataOrder::LayerMajor, data)
}

impl GpuScene {
    /// Can run on a background thread.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene: Arc<Scene>) -> Result<Self, TooLarge> {
        let limit = device.limits().max_buffer_size;
        for bytes in [
            size_of_val(&*scene.prims),
            size_of_val(&*scene.vertices),
            size_of_val(&*scene.indices),
            size_of_val(&*scene.marks),
        ] {
            if bytes as u64 > limit {
                return Err(TooLarge {
                    bytes: bytes as u64,
                    limit,
                });
            }
        }
        let labels = &scene.labels;
        let letters = picture(device, queue, [labels.size[0], labels.size[1], 1], &labels.picture);
        Ok(Self {
            prims: buffer(device, &scene.prims, wgpu::BufferUsages::VERTEX),
            vertices: buffer(device, &scene.vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer(device, &scene.indices, wgpu::BufferUsages::INDEX),
            marks: buffer(device, &scene.marks, wgpu::BufferUsages::VERTEX),
            letters: letters.create_view(&Default::default()),
            scene,
        })
    }

    /// Bytes it takes on the graphics card.
    pub fn bytes(&self) -> u64 {
        let [w, h] = self.scene.labels.size.map(u64::from);
        [&self.prims, &self.vertices, &self.indices, &self.marks]
            .map(|b| b.size())
            .iter()
            .sum::<u64>()
            + w * h
    }
}

/// A buffer written anew when what it holds changes.
pub(crate) struct Stream {
    pub buffer: wgpu::Buffer,
    pub len: u32,
}

impl Stream {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: Self::room(device, 4096),
            len: 0,
        }
    }

    fn room(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn write<T: Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[T]) {
        let most = (device.limits().max_buffer_size / 2) as usize / size_of::<T>();
        let data = &data[..data.len().min(most)];
        let bytes: &[u8] = cast_slice(data);
        if bytes.len() as u64 > self.buffer.size() {
            self.buffer = Self::room(device, (bytes.len() as u64).next_power_of_two());
        }
        queue.write_buffer(&self.buffer, 0, bytes);
        self.len = data.len() as u32;
    }
}

struct GpuLight {
    light: Arc<Light>,
    /// When it was first drawn.
    from: Option<f64>,
    prims: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

pub(crate) struct GpuPainting {
    pub painting: Arc<Painting>,
    pub tiles: wgpu::Buffer,
    pub prims: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GpuPainting {
    // shortcut: copied while drawing, up to 60 MB for the largest boards. Hand it to another thread if that shows.
    pub fn new(device: &wgpu::Device, p: &Arc<Painting>) -> Self {
        Self {
            tiles: buffer(device, &p.tiles, wgpu::BufferUsages::VERTEX),
            prims: buffer(device, &p.net.prims, wgpu::BufferUsages::VERTEX),
            vertices: buffer(device, &p.net.vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer(device, &p.net.indices, wgpu::BufferUsages::INDEX),
            painting: p.clone(),
        }
    }
}

struct Masks {
    size: [u32; 2],
    views: Vec<wgpu::TextureView>,
    bind: Option<wgpu::BindGroup>,
}

/// What the marks that stay between frames were made from.
type Marked = (Arc<Vec<Item>>, Option<Item>, Arc<Vec<(Point, Point)>>, usize, f32);

/// Draws views of a scene. It remembers the last one so that changes can settle softly, so keep one
/// for each canvas, and give each `draw` a `submit` of its own.
pub struct Renderer {
    linear: bool,
    mask: wgpu::RenderPipeline,
    area: wgpu::RenderPipeline,
    lit: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    lit_area: wgpu::RenderPipeline,
    ink: wgpu::RenderPipeline,
    letter: wgpu::RenderPipeline,
    page: wgpu::RenderPipeline,
    page_area: wgpu::RenderPipeline,
    sheet: wgpu::RenderPipeline,
    paint: wgpu::RenderPipeline,
    globals_layout: wgpu::BindGroupLayout,
    letters_layout: wgpu::BindGroupLayout,
    sheet_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    globals: wgpu::Buffer,
    lit_globals: wgpu::Buffer,
    sheets: wgpu::Buffer,
    blank: wgpu::TextureView,
    /// For copper that no light travels along.
    no_field: wgpu::TextureView,
    bind: wgpu::BindGroup,
    masks: Masks,
    letters: Stream,
    letters_bind: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    /// Marks that stay between frames, and those that change with each one.
    still: Stream,
    marked: Option<Marked>,
    moving: Stream,
    light: Option<GpuLight>,
    painting: Option<GpuPainting>,
    /// How strongly the painting shows, so it can come and go softly.
    painted_by: f32,
    /// The globals of each painted layer.
    painted: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    /// How strongly the light shows, so it can fade away.
    lit_by: f32,
    levels: Vec<[f32; 2]>,
    last: Option<f64>,
}

/// One pass's worth of a layer: runs of prims and runs of triangle corners.
#[derive(Default)]
pub(crate) struct Draws {
    pub prims: Vec<Range<u32>>,
    pub corners: Vec<Range<u32>>,
}

pub(crate) fn globals_binding(binding: u32, size: u64, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: NonZeroU64::new(size),
        },
        count: None,
    }
}

pub(crate) fn picture_binding(binding: u32, array: bool, smooth: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: smooth },
            view_dimension: if array {
                wgpu::TextureViewDimension::D2Array
            } else {
                wgpu::TextureViewDimension::D2
            },
            multisampled: false,
        },
        count: None,
    }
}

pub(crate) fn sampler_binding(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub(crate) fn array_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

impl Renderer {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = &device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let globals_layout = layout(&[
            globals_binding(0, size_of::<Globals>() as u64, false),
            picture_binding(1, true, true),
            sampler_binding(2),
        ]);
        let letters_layout = layout(&[picture_binding(0, false, true), sampler_binding(1)]);
        let mut entries = vec![globals_binding(0, size_of::<Sheet>() as u64, true)];
        entries.extend((1..=4).map(|i| picture_binding(i, false, false)));
        let sheet_layout = layout(&entries);

        let prim = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2, 2 => Float32, 3 => Float32, 4 => Uint32, 5 => Uint32];
        let ink = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2, 2 => Float32, 3 => Float32, 4 => Uint32, 5 => Uint32,
            6 => Uint32, 7 => Float32, 8 => Float32, 9 => Float32];
        let corner = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Snorm16x2, 2 => Uint32];
        let letter =
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint16x4, 3 => Uint32, 4 => Float32];
        let step = |stride: usize, each: wgpu::VertexStepMode, attributes| {
            [Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: each,
                attributes,
            })]
        };
        use wgpu::VertexStepMode::{Instance, Vertex as Each};
        let prims = step(size_of::<Prim>(), Instance, prim);
        let inks = step(size_of::<Ink>(), Instance, ink);
        let corners = step(size_of::<Vertex>(), Each, corner);
        let letters = step(size_of::<Letter>(), Instance, letter);
        let tile = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32, 2 => Unorm16x4];
        let tiles = step(size_of::<Tile>(), Instance, tile);

        let strongest = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let strongest = wgpu::BlendState {
            color: strongest,
            alpha: strongest,
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let pipeline = |vertex: &str,
                        fragment,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        second: Option<&wgpu::BindGroupLayout>,
                        (format, blend)| {
            let mut groups = vec![Some(&globals_layout)];
            groups.extend(second.map(Some));
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
            let topology = if vertex.ends_with("area_vertex") {
                wgpu::PrimitiveTopology::TriangleList
            } else {
                wgpu::PrimitiveTopology::TriangleStrip
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (mask, screen) = ((MASK, strongest), (format, over));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = |size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = uniform(size_of::<Globals>() as u64);
        let blank = picture(device, queue, [1, 1, 1], &[0]);
        let bind = Self::bind_globals(device, &globals_layout, &globals, &array_view(&blank), &sampler);
        Self {
            linear: format.remove_srgb_suffix() != format,
            mask: pipeline("mask_vertex", "mask_fragment", &prims, None, mask),
            area: pipeline("area_vertex", "area_fragment", &corners, None, mask),
            lit: pipeline("lit_vertex", "lit_fragment", &prims, None, mask),
            glow: pipeline("glow_vertex", "lit_fragment", &prims, None, mask),
            lit_area: pipeline("area_vertex", "lit_area_fragment", &corners, None, mask),
            ink: pipeline("ink_vertex", "ink_fragment", &inks, None, screen),
            page: pipeline("page_vertex", "page_fragment", &inks, None, screen),
            page_area: pipeline("page_area_vertex", "page_area_fragment", &corners, None, screen),
            letter: pipeline(
                "letter_vertex",
                "letter_fragment",
                &letters,
                Some(&letters_layout),
                screen,
            ),
            sheet: pipeline("sheet_vertex", "sheet_fragment", &[], Some(&sheet_layout), screen),
            paint: pipeline("paint_vertex", "paint_fragment", &tiles, Some(&sheet_layout), screen),
            lit_globals: uniform(size_of::<Globals>() as u64),
            sheets: uniform(SHEETS as u64 * SHEET_STRIDE),
            blank: blank.create_view(&Default::default()),
            no_field: array_view(&blank),
            masks: Masks {
                size: [0, 0],
                views: vec![],
                bind: None,
            },
            letters: Stream::new(device),
            letters_bind: None,
            still: Stream::new(device),
            marked: None,
            moving: Stream::new(device),
            light: None,
            painting: None,
            painted_by: 0.0,
            painted: vec![],
            lit_by: 0.0,
            levels: vec![[0.0; 2]; LAYERS],
            last: None,
            globals_layout,
            letters_layout,
            sheet_layout,
            sampler,
            globals,
            bind,
        }
    }

    fn bind_globals(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        field: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(field),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Bytes of its own pictures on the graphics card. They grow with the canvas.
    pub fn bytes(&self) -> u64 {
        self.masks.views.len() as u64 * 4 * self.masks.size[0] as u64 * self.masks.size[1] as u64
    }

    fn make_room(&mut self, device: &wgpu::Device, size: [u32; 2], count: usize) {
        if self.masks.size != size {
            self.masks = Masks {
                size,
                views: vec![],
                bind: None,
            };
        }
        if self.masks.views.len() >= count && self.masks.bind.is_some() {
            return;
        }
        while self.masks.views.len() < count {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("mask"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MASK,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            self.masks.views.push(texture.create_view(&Default::default()));
        }
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &self.sheets,
                offset: 0,
                size: NonZeroU64::new(size_of::<Sheet>() as u64),
            }),
        }];
        entries.extend((0..4).map(|i| wgpu::BindGroupEntry {
            binding: i as u32 + 1,
            resource: wgpu::BindingResource::TextureView(self.masks.views.get(i).unwrap_or(&self.blank)),
        }));
        self.masks.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.sheet_layout,
            entries: &entries,
        }));
    }

    /// Moves layer strengths and the light on by the time since the last frame. True while anything is on its way.
    fn settle(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) -> bool {
        let step = match (self.last, view.time) {
            (Some(a), Some(b)) => (1.0 - (-(b - a).max(0.0) / SETTLE).exp()) as f32,
            _ => 1.0,
        };
        self.last = view.time;
        let mut busy = false;
        let mut ease = |v: &mut f32, to: f32| {
            *v += (to - *v) * step;
            if (*v - to).abs() < 0.004 {
                *v = to;
            } else {
                busy = true;
            }
        };
        for (i, level) in self.levels.iter_mut().enumerate() {
            let to = match i {
                THROUGH | VIAS | BOARD => (1.0, 1.0),
                LIT => (0.0, 0.0),
                _ => view.level(&scene.board, LayerId(i as u8)),
            };
            ease(&mut level[0], to.0);
            ease(&mut level[1], to.1);
        }
        let lit = view.light.is_some() && view.painting.is_none();
        ease(&mut self.lit_by, if lit { 1.0 } else { 0.0 });
        ease(&mut self.painted_by, if view.painting.is_some() { 1.0 } else { 0.0 });
        if self.painted_by == 0.0 {
            self.painting = None;
        }
        if let Some(p) = view
            .painting
            .as_ref()
            .filter(|p| self.painting.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.painting, p)))
        {
            self.painting = Some(GpuPainting::new(device, p));
        }
        if self.lit_by == 0.0 {
            self.light = None;
        }
        if let Some(light) = view
            .light
            .as_ref()
            .filter(|_| lit)
            .filter(|l| self.light.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l)))
        {
            let field = light.field.as_ref().filter(|f| !f.data.is_empty());
            let field = match field {
                Some(f) => picture(
                    device,
                    queue,
                    [f.size[0] as u32, f.size[1] as u32, f.layers.len() as u32],
                    &f.data,
                ),
                None => picture(device, queue, [1, 1, 1], &[0]),
            };
            self.light = Some(GpuLight {
                from: view.time,
                prims: buffer(device, &light.prims, wgpu::BufferUsages::VERTEX),
                vertices: buffer(device, &light.vertices, wgpu::BufferUsages::VERTEX),
                indices: buffer(device, &light.indices, wgpu::BufferUsages::INDEX),
                bind: Self::bind_globals(
                    device,
                    &self.globals_layout,
                    &self.lit_globals,
                    &array_view(&field),
                    &self.sampler,
                ),
                light: light.clone(),
            });
        }
        busy || self.front(view) < 1.0 && self.light.is_some()
    }

    /// How far the light has come, from 0 to 1.
    fn front(&self, view: &View) -> f32 {
        match (self.light.as_ref().and_then(|l| l.from), view.time) {
            (Some(a), Some(b)) => ((b - a) / TRAVEL).clamp(0.0, 1.0) as f32,
            _ => 1.0,
        }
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
        let front = self.front(view);
        let area = Seen::new(scene, view, size);
        let detail = Scene::level(view.camera.scale);

        // Which layers have something to draw, lowest first.
        let order = order(&scene.board, view);
        let base: Vec<(usize, Draws)> = order
            .iter()
            .filter(|&&l| self.levels[l] != [0.0; 2])
            .map(|&l| (l, area.layer(scene, l, detail, self.levels[l][1] > 0.0)))
            .filter(|(_, d)| !d.prims.is_empty() || !d.corners.is_empty())
            .collect();
        let shown = copper_mask(
            &scene.board,
            (0..128).map(LayerId).filter(|&l| view.shows(&scene.board, l)).collect(),
        );
        let lit: Vec<usize> = match &self.light {
            Some(l) => {
                let mut on: BTreeSet<usize> = l.light.runs.iter().filter(|r| r.1 & shown != 0).map(|r| r.0).collect();
                on.extend(l.light.fills.iter().map(|&f| scene.fills[f].layer.0 as usize));
                let shows = |l: usize| {
                    l == LIT || shown & copper_mask(&scene.board, [LayerId(l as u8)].into_iter().collect()) != 0
                };
                order
                    .iter()
                    .copied()
                    .chain([LIT])
                    .filter(|l| on.contains(l) && shows(*l))
                    .collect()
            }
            None => vec![],
        };

        let globals = self.globals_for(scene, view, size, &base, shown);
        queue.write_buffer(&self.globals, 0, bytes_of(&globals));
        self.write_marks(device, queue, scene, view);
        let (mut letters, mut inks) = (vec![], vec![]);
        scene.labels.frame(scene, view, size, &mut letters, &mut inks);
        marks(&view.marks, view.pixel_ratio, scene.origin, &mut inks);
        self.letters.write(device, queue, &letters);
        self.moving.write(device, queue, &inks);
        if self.letters_bind.as_ref().is_none_or(|b| b.0 != gpu.letters) {
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.letters_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&gpu.letters),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.letters_bind = Some((gpu.letters.clone(), bind));
        }

        let painted = self.painted(scene, view, &order);
        // The glow of all lit copper takes one channel, below one for each lit layer.
        let lit_channels = if lit.is_empty() { 0 } else { lit.len() + 1 };
        let widest = base.len().max(lit_channels).max(painted.len()).min(BATCH);
        self.make_room(device, size, widest.div_ceil(4));
        let base_batches = base.len().div_ceil(BATCH).max(1);
        // Painted copper takes one more, for the veil over everything below it.
        let batches = base_batches + lit_channels.div_ceil(BATCH) + usize::from(!painted.is_empty());
        let mut sheets = vec![0u8; SHEETS.min(batches) * SHEET_STRIDE as usize];
        let mut put = |i: usize, sheet: &Sheet| {
            let at = i * SHEET_STRIDE as usize;
            if let Some(room) = sheets.get_mut(at..at + size_of::<Sheet>()) {
                room.copy_from_slice(bytes_of(sheet));
            }
        };
        for i in 0..base_batches {
            put(i, &base_sheet(view, &globals, &base, i));
        }
        let veil = |by: f32| {
            let dark = if view.mode == LayerMode::Only { 0.35 } else { 0.68 };
            let [r, g, b, _] = view.theme.ground;
            [r, g, b, dark * by]
        };
        let fade = |c: Colour, a: f32| [c[0], c[1], c[2], c[3] * a * self.lit_by];
        let colours: Vec<Colour> = [fade(view.theme.glow, 0.9)]
            .into_iter()
            .chain(lit.iter().map(|&l| fade(globals.palette[l], 1.0)))
            .collect();
        for (i, part) in colours.chunks(BATCH).enumerate().take(lit_channels) {
            let mut sheet = Sheet {
                under: if i == 0 {
                    veil((front * 3.0).min(1.0) * self.lit_by)
                } else {
                    [0.0; 4]
                },
                counts: [part.len() as u32, 0, 0, 0],
                ..Default::default()
            };
            sheet.colours[..part.len()].copy_from_slice(part);
            put(base_batches + i, &sheet);
        }
        // Temperature covers the whole board, so there is nothing left to dim.
        if painted.iter().any(|p| p.1 == Through::Nets) {
            let under = veil(self.painted_by);
            put(
                batches - 1,
                &Sheet {
                    under,
                    ..Default::default()
                },
            );
        }
        queue.write_buffer(&self.sheets, 0, &sheets);
        for (i, p) in painted.iter().enumerate() {
            let g = self.painted_globals(&globals, scene, view, p, i);
            self.write_painted(device, queue, i, &g);
        }
        if let Some(l) = &self.light {
            queue.write_buffer(
                &self.lit_globals,
                0,
                bytes_of(&lit_globals(globals, l, scene, view, &lit, front)),
            );
        }

        for i in 0..batches.min(SHEETS) {
            if i < base_batches {
                let part = base.chunks(BATCH).nth(i).unwrap_or_default();
                for (k, four) in part.chunks(4).enumerate() {
                    self.base_pass(encoder, gpu, &self.masks.views[k], four);
                }
            } else if i + 1 == batches && !painted.is_empty() {
                self.paint_masks(encoder, gpu, &painted, &area, detail);
            } else if let Some(light) = &self.light {
                let first = (i - base_batches) * BATCH;
                for (k, at) in (first..lit_channels.min(first + BATCH)).step_by(4).enumerate() {
                    // The glow is channel 0, so the layers start from 1.
                    let four = &lit[at.saturating_sub(1)..(at + 3).min(lit.len())];
                    self.lit_pass(encoder, gpu, light, &self.masks.views[k], four, at == 0, shown, detail);
                }
            }
            let load = if i == 0 {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            };
            let mut pass = begin(encoder, target, load);
            pass.set_bind_group(0, &self.bind, &[]);
            if let Some(bind) = &self.masks.bind {
                pass.set_pipeline(&self.sheet);
                pass.set_bind_group(1, bind, &[(i as u64 * SHEET_STRIDE) as u32]);
                pass.draw(0..3, 0..1);
                if i + 1 == batches
                    && let Some(p) = &self.painting
                {
                    pass.set_pipeline(&self.paint);
                    pass.set_vertex_buffer(0, p.tiles.slice(..));
                    for (one, own) in painted.iter().zip(&self.painted) {
                        pass.set_bind_group(0, &own.1, &[]);
                        pass.draw(0..4, one.2.clone());
                    }
                    pass.set_bind_group(0, &self.bind, &[]);
                }
            }
            if i + 1 == base_batches {
                self.draw_marks(&mut pass, gpu, &area, 0..scene.spans);
            }
            if i + 1 == batches.min(SHEETS) {
                self.draw_marks(&mut pass, gpu, &area, scene.spans..scene.marks.len() as u32);
                self.draw_inks(&mut pass, &self.still);
                if let Some((_, bind)) = self.letters_bind.as_ref().filter(|_| self.letters.len > 0) {
                    pass.set_pipeline(&self.letter);
                    pass.set_bind_group(1, bind, &[]);
                    pass.set_vertex_buffer(0, self.letters.buffer.slice(..));
                    pass.draw(0..4, 0..self.letters.len);
                }
                self.draw_inks(&mut pass, &self.moving);
            }
        }
        busy
    }

    /// What is painted in this picture, lowest first.
    fn painted(&self, scene: &Scene, view: &View, order: &[usize]) -> Vec<Painted> {
        let Some(p) = &self.painting else { return vec![] };
        let on = |l: usize| {
            let mine = p.painting.layers.iter().filter(move |r| r.0.0 as usize == l);
            mine.filter(|r| match r.1 {
                Through::Nets => view.shows(&scene.board, r.0),
                _ => r.0 == view.active,
            })
        };
        // A board has at most 32 copper layers, and those beyond the nearest 16 would hardly show.
        let mut all: Vec<Painted> = order.iter().flat_map(|&l| on(l)).cloned().collect();
        all.drain(..all.len().saturating_sub(BATCH));
        all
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
        let strength = match p.1 {
            Through::Nets => {
                g.layers[p.0.0 as usize] = mine;
                g.layers[LIT] = mine;
                if p.0 == view.active {
                    1.0
                } else {
                    self.levels[p.0.0 as usize][0]
                }
            }
            Through::Copper => {
                g.layers[p.0.0 as usize] = mine;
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

    fn write_painted(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, i: usize, g: &Globals) {
        if self.painted.len() == i {
            let own = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size_of::<Globals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = Self::bind_globals(device, &self.globals_layout, &own, &self.no_field, &self.sampler);
            self.painted.push((own, bind));
        }
        queue.write_buffer(&self.painted[i].0, 0, bytes_of(g));
    }

    /// The copper of every painted layer, each in a channel of its own.
    fn paint_masks(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        painted: &[Painted],
        area: &Seen,
        detail: usize,
    ) {
        let Some(on) = &self.painting else { return };
        for (k, four) in painted.chunks(4).enumerate() {
            let mut pass = begin(
                encoder,
                &self.masks.views[k],
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
            for ((l, through, _), own) in four.iter().zip(&self.painted[k * 4..]) {
                pass.set_bind_group(0, &own.1, &[]);
                let l = l.0 as usize;
                let from = match through {
                    Through::Nets => {
                        self.net_masks(&mut pass, gpu, on, l, detail);
                        continue;
                    }
                    Through::Copper => l,
                    Through::Board => BOARD,
                };
                self.draw_layer(&mut pass, gpu, &area.layer(&gpu.scene, from, detail, true));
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
        pass.set_pipeline(&self.lit_area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
        for f in fills() {
            pass.draw_indexed(f.mesh[detail].clone(), 0, 0..1);
        }
        // Pads of odd shapes come with every layer, but only have squares to show on their own.
        if !net.indices.is_empty() {
            pass.set_vertex_buffer(0, on.vertices.slice(..));
            pass.set_index_buffer(on.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..net.indices.len() as u32, 0, 0..1);
        }
        pass.set_pipeline(&self.lit);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for f in fills() {
            pass.draw(0..4, f.edges[detail].clone());
        }
        pass.set_vertex_buffer(0, on.prims.slice(..));
        for run in net
            .runs
            .iter()
            .filter(|r| (r.0 == layer || r.0 == LIT) && r.1 & bit != 0)
        {
            pass.draw(0..4, run.2.clone());
        }
    }

    fn draw_layer(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, draws: &Draws) {
        pass.set_pipeline(&self.area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
        for run in &draws.corners {
            pass.draw_indexed(run.clone(), 0, 0..1);
        }
        pass.set_pipeline(&self.mask);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for run in &draws.prims {
            pass.draw(0..4, run.clone());
        }
    }

    fn base_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        target: &wgpu::TextureView,
        layers: &[(usize, Draws)],
    ) {
        let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        pass.set_bind_group(0, &self.bind, &[]);
        for l in layers {
            self.draw_layer(&mut pass, gpu, &l.1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lit_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        light: &GpuLight,
        target: &wgpu::TextureView,
        layers: &[usize],
        glow: bool,
        shown: u32,
        detail: usize,
    ) {
        let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        pass.set_bind_group(0, &light.bind, &[]);
        let fills = || {
            light
                .light
                .fills
                .iter()
                .map(|&f| &gpu.scene.fills[f])
                .filter(|f| layers.contains(&(f.layer.0 as usize)))
        };
        pass.set_pipeline(&self.lit_area);
        pass.set_vertex_buffer(0, gpu.vertices.slice(..));
        pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
        for f in fills() {
            pass.draw_indexed(f.mesh[detail].clone(), 0, 0..1);
        }
        if layers.contains(&LIT) && !light.light.indices.is_empty() {
            // shortcut: lit pads of odd shapes ignore which copper layers show, give them runs of their own if that is ever noticed
            pass.set_vertex_buffer(0, light.vertices.slice(..));
            pass.set_index_buffer(light.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..light.light.indices.len() as u32, 0, 0..1);
        }
        pass.set_pipeline(&self.lit);
        pass.set_vertex_buffer(0, gpu.prims.slice(..));
        for f in fills() {
            pass.draw(0..4, f.edges[detail].clone());
        }
        pass.set_vertex_buffer(0, light.prims.slice(..));
        let runs = || light.light.runs.iter().filter(|r| r.1 & shown != 0);
        for run in runs().filter(|r| layers.contains(&r.0)) {
            pass.draw(0..4, run.2.clone());
        }
        if glow {
            pass.set_pipeline(&self.glow);
            for run in runs() {
                pass.draw(0..4, run.2.clone());
            }
        }
    }

    fn draw_marks(&self, pass: &mut wgpu::RenderPass, gpu: &GpuScene, area: &Seen, wanted: Range<u32>) {
        pass.set_pipeline(&self.ink);
        pass.set_vertex_buffer(0, gpu.marks.slice(..));
        let mut runs = vec![];
        area.runs(&gpu.scene.mark_chunks, &mut runs);
        for r in runs {
            let r = r.start.max(wanted.start)..r.end.min(wanted.end);
            if !r.is_empty() {
                pass.draw(0..4, r);
            }
        }
    }

    fn draw_inks(&self, pass: &mut wgpu::RenderPass, inks: &Stream) {
        if inks.len > 0 {
            pass.set_pipeline(&self.ink);
            pass.set_vertex_buffer(0, inks.buffer.slice(..));
            pass.draw(0..4, 0..inks.len);
        }
    }

    fn globals_for(&self, scene: &Scene, view: &View, size: [u32; 2], base: &[(usize, Draws)], shown: u32) -> Globals {
        let c = &view.camera;
        let s = &view.strengths;
        // The camera's place in whole nanometres, and what is left over.
        let at = [c.centre[0] - scene.origin.x as f64, c.centre[1] - scene.origin.y as f64].map(|v| v.clamp(-1e9, 1e9));
        let mut layers = [[0.0; 4]; LAYERS];
        for (i, (l, _)) in base.iter().enumerate() {
            let least = if is_edge(&scene.board, LayerId((*l).min(255) as u8)) {
                0.75 * view.pixel_ratio
            } else {
                0.0
            };
            layers[*l] = [(i % 4) as f32, self.levels[*l][0], self.levels[*l][1], least];
        }
        Globals {
            half: [size[0] as f32 / 2.0, size[1] as f32 / 2.0],
            flip: if c.flipped { -view.width } else { view.width },
            scale: c.scale as f32,
            centre: at.map(|v| v.floor() as i32),
            part: at.map(|v| (v - v.floor()) as f32),
            // Rounded places can be a few nanometres off a straight edge.
            inset: 0.5 + 24.0 * c.scale as f32,
            ratio: view.pixel_ratio,
            shown,
            active_mask: copper_mask(&scene.board, [view.active].into_iter().collect()),
            others: view.others(),
            front: 1.0,
            field_scale: 0.0,
            halo: 1.2 * view.pixel_ratio,
            field_from: [0.0; 2],
            linear: if self.linear { 1.0 } else { 0.0 },
            fade: 1.0,
            classes: [s.tracks, s.pads, s.vias, 1.0, 1.0, s.outlines, 1.0, 1.0],
            layers,
            palette: palette(view),
            paint: [0.0; 4],
            ramp: RAMP,
        }
    }

    /// Outlines of what is selected and the ratsnest, which change far less often than the view moves.
    fn write_marks(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let from = (
            view.selected.clone(),
            view.hovered,
            view.ratsnest.clone(),
            scene as *const Scene as usize,
            view.pixel_ratio,
        );
        let same = |m: &Marked| {
            Arc::ptr_eq(&m.0, &from.0) && m.1 == from.1 && Arc::ptr_eq(&m.2, &from.2) && (m.3, m.4) == (from.3, from.4)
        };
        if self.marked.as_ref().is_some_and(same) {
            return;
        }
        let ratio = view.pixel_ratio;
        let mut out = vec![];
        for &(a, b) in view.ratsnest.iter() {
            line(a, b, scene.origin, Palette::Ground, 4.0 * ratio, 0.0, &mut out);
        }
        for &(a, b) in view.ratsnest.iter() {
            line(a, b, scene.origin, Palette::Ink, 1.5 * ratio, 0.0, &mut out);
        }
        if let Some(h) = view.hovered.filter(|h| !view.selected.contains(h)) {
            around(scene, h, Palette::Ink, 2.5 * ratio, 1.2 * ratio, &mut out);
        }
        for &s in view.selected.iter() {
            around(scene, s, Palette::Gold, 3.0 * ratio, 2.0 * ratio, &mut out);
        }
        self.still.write(device, queue, &out);
        self.marked = Some(from);
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

/// The part of the scene in view.
pub(crate) struct Seen {
    pub min: [i64; 2],
    pub max: [i64; 2],
    /// Things smaller than this have faded away.
    pub small: f32,
}

impl Seen {
    fn new(scene: &Scene, view: &View, size: [u32; 2]) -> Self {
        // A few pixels more, for soft edges and lines drawn wider than they are.
        let slack = (4.0 * view.pixel_ratio.max(1.0) as f64 / view.camera.scale) as Nm;
        let mut r = view.camera.area(size).grown(slack);
        // More fits in sideways while the board turns over.
        let more = ((r.max.x - r.min.x) as f32 / 2.0 * (1.0 / view.width - 1.0)) as Nm;
        (r.min.x, r.max.x) = (r.min.x - more, r.max.x + more);
        Self {
            min: [r.min.x - scene.origin.x, r.min.y - scene.origin.y],
            max: [r.max.x - scene.origin.x, r.max.y - scene.origin.y],
            small: 1.8 * view.pixel_ratio / view.camera.scale as f32,
        }
    }

    /// Adds the runs of the chunks in view, joined where one follows the last.
    fn runs(&self, chunks: &[Chunk], out: &mut Vec<Range<u32>>) {
        for c in chunks {
            let away = (0..2).any(|i| (c.max[i] as i64) < self.min[i] || (c.min[i] as i64) > self.max[i]);
            if away || c.size > 0.0 && c.size < self.small {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.end == c.run.start => last.end = c.run.end,
                _ => out.push(c.run.clone()),
            }
        }
    }

    pub fn layer(&self, scene: &Scene, layer: usize, detail: usize, areas: bool) -> Draws {
        let mut out = Draws::default();
        let Some(part) = scene.parts.get(layer) else { return out };
        self.runs(&scene.chunks[part.plain.clone()], &mut out.prims);
        self.runs(&scene.chunks[part.fine[detail].clone()], &mut out.prims);
        self.runs(&scene.mesh_chunks[part.mesh[detail].clone()], &mut out.corners);
        if areas {
            let filled = self.areas(scene, layer, detail);
            out.prims.extend(filled.prims);
            out.corners.extend(filled.corners);
        }
        out
    }

    /// Only the filled areas of a layer.
    pub fn areas(&self, scene: &Scene, layer: usize, detail: usize) -> Draws {
        let mut out = Draws::default();
        let Some(part) = scene.parts.get(layer) else { return out };
        let (edges, triangles) = &part.areas[detail];
        self.runs(&scene.chunks[edges.clone()], &mut out.prims);
        self.runs(&scene.mesh_chunks[triangles.clone()], &mut out.corners);
        out
    }
}

/// Layers from the furthest to the nearest, as the board is seen.
fn order(board: &Board, view: &View) -> Vec<usize> {
    let near = if view.camera.flipped { Side::Bottom } else { Side::Top };
    let depth = |i: usize| if view.camera.flipped { i as i32 } else { -(i as i32) };
    let mut all: Vec<((i32, i32), usize)> = vec![((0, 0), BOARD), ((11, 0), THROUGH), ((12, 0), VIAS)];
    let copper: Vec<LayerId> = board.copper().collect();
    for (i, l) in board.layers.iter().take(THROUGH).enumerate() {
        let active = view.active.0 as usize == i;
        let far = l.side != near && l.side != Side::Inner;
        let rank = match l.kind {
            LayerKind::Copper(_) if active => 7,
            LayerKind::Copper(_) => 6,
            LayerKind::Edge => 19,
            _ if active => 18,
            LayerKind::Fab => {
                if far {
                    1
                } else {
                    14
                }
            }
            LayerKind::Courtyard => {
                if far {
                    2
                } else {
                    15
                }
            }
            LayerKind::Silk => {
                if far {
                    3
                } else {
                    13
                }
            }
            LayerKind::Paste => {
                if far {
                    4
                } else {
                    9
                }
            }
            LayerKind::Adhesive => {
                if far {
                    4
                } else {
                    10
                }
            }
            LayerKind::Mask => {
                if far {
                    5
                } else {
                    8
                }
            }
            LayerKind::Margin => 16,
            LayerKind::User => 17,
        };
        let place = copper.iter().position(|c| c.0 as usize == i).unwrap_or(i);
        all.push(((rank, depth(place)), i));
    }
    all.sort_unstable();
    all.into_iter().map(|l| l.1).collect()
}

fn palette(view: &View) -> [Colour; PALETTE] {
    let t = &view.theme;
    let mut out = [t.faint; PALETTE];
    for (to, from) in out.iter_mut().zip(t.layers.iter().take(THROUGH)) {
        *to = *from;
    }
    let faded = |c: Colour, a: f32| [c[0], c[1], c[2], c[3] * a];
    let mut set = |p: usize, c| out[p] = c;
    set(THROUGH, t.ring);
    // A little darker than pads, but just as solid, so tracks do not show through.
    set(
        VIAS,
        [0, 1, 2, 3].map(|i| {
            if i < 3 {
                t.ring[i] * 0.8 + t.ground[i] * 0.2
            } else {
                t.ring[i]
            }
        }),
    );
    set(BOARD, t.board);
    set(LIT, t.gold);
    set(Palette::Hole as usize, t.ground);
    set(Palette::Ink as usize, t.ink);
    set(Palette::Ground as usize, t.ground);
    set(Palette::Gold as usize, t.gold);
    set(Palette::Error as usize, t.error);
    set(Palette::Action as usize, t.action);
    set(Palette::ActionFaint as usize, faded(t.action, 0.1));
    set(Palette::OnCopper as usize, t.on_copper);
    set(Palette::OnGold as usize, t.on_gold);
    set(Palette::Halo as usize, t.ground);
    out
}

fn base_sheet(view: &View, g: &Globals, base: &[(usize, Draws)], batch: usize) -> Sheet {
    let part = base.chunks(BATCH).nth(batch).unwrap_or_default();
    let mut sheet = Sheet {
        under: if batch == 0 { view.theme.ground } else { [0.0; 4] },
        counts: [part.len() as u32, 0, 0, 0],
        ..Default::default()
    };
    for (to, (l, _)) in sheet.colours.iter_mut().zip(part) {
        if *l == BOARD {
            // It goes under the grid, and so not with the layers.
            sheet.board = g.palette[*l];
        } else {
            *to = g.palette[*l];
        }
    }
    let grid = view.grid.filter(|_| batch == 0);
    set_grid(&mut sheet, grid, &view.camera, view.pixel_ratio, view.theme.grid);
    sheet
}

fn set_grid(sheet: &mut Sheet, grid: Option<Grid>, camera: &Camera, ratio: f32, colour: Colour) {
    if let Some(grid) = grid.filter(|grid| grid.step > 0) {
        let (scale, ratio) = (camera.scale, ratio as f64);
        // Tens of steps stand in for single ones once those are too close to tell apart.
        let mut step = grid.step as f64;
        while step * scale < 6.0 * ratio {
            step *= 10.0;
        }
        let near = |step: f64| {
            let off = |origin: Nm, centre: f64| (((origin as f64 - centre).rem_euclid(step)) * scale) as f32;
            [
                off(grid.origin.x, camera.centre[0]),
                off(grid.origin.y, camera.centre[1]),
            ]
        };
        let (fine, clear) = (near(step), near(step * 10.0));
        let t = ((step * scale / ratio - 6.0) / 8.0).clamp(0.0, 1.0);
        sheet.grid = [
            (step * scale) as f32,
            (step * 10.0 * scale) as f32,
            (t * t * (3.0 - 2.0 * t)) as f32,
            0.0,
        ];
        sheet.grid_at = [fine[0], fine[1], clear[0], clear[1]];
        sheet.grid_colour = colour;
        sheet.counts[1] = grid.lines as u32;
    }
}

fn lit_globals(base: Globals, gpu: &GpuLight, scene: &Scene, view: &View, lit: &[usize], front: f32) -> Globals {
    let mut g = base;
    g.front = front;
    g.classes = [1.0; 8];
    g.layers = [[0.0; 4]; LAYERS];
    let field = gpu.light.field.as_ref();
    // However many planes are lit one above the other, together they let what is below them through.
    let planes = lit
        .iter()
        .filter(|&&l| l != view.active.0 as usize && field.is_some_and(|f| f.layers.iter().any(|k| k.0 as usize == l)))
        .count();
    let plane = 1.0 - 0.65f32.powf(1.0 / planes.max(1) as f32);
    for (i, &l) in lit.iter().enumerate() {
        let at = field
            .and_then(|f| f.layers.iter().position(|k| k.0 as usize == l))
            .unwrap_or(0);
        let area = if l == view.active.0 as usize { 0.42 } else { plane };
        g.layers[l] = [((i + 1) % 4) as f32, 1.0, area, at as f32];
    }
    if let Some(f) = field {
        let square = f.square as f64;
        g.field_scale = (1.0 / (view.camera.scale * square)) as f32;
        g.field_from = [
            ((view.camera.centre[0] - f.min.x as f64) / square) as f32,
            ((view.camera.centre[1] - f.min.y as f64) / square) as f32,
        ];
    }
    debug_assert!(
        lit.iter()
            .all(|&l| l == LIT || is_copper(&scene.board, LayerId(l as u8)))
    );
    g
}

/// A line as wide on screen whatever the zoom.
fn line(a: Point, b: Point, origin: Point, colour: Palette, width: f32, dash: f32, out: &mut Vec<Ink>) {
    let solid = Solid::Line { a, b, r: 0.0 };
    out.extend(Prim::new(&solid, Class::Graphic, 0, origin).map(|prim| Ink {
        prim,
        colour: colour as u32,
        grow: width / 2.0,
        dash,
        ..Default::default()
    }));
}

/// An outline a little way off an item.
fn around(scene: &Scene, item: Item, colour: Palette, off: f32, width: f32, out: &mut Vec<Ink>) {
    let mut shapes = solids(&scene.board, item);
    if matches!(item, Item::Footprint(_)) {
        // A part's outline is a box, and as one it gets round corners.
        let r = scene.item_bounds(item);
        shapes = vec![Solid::Box {
            c: Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y)),
            half: ((r.max.x - r.min.x) as f64 / 2.0, (r.max.y - r.min.y) as f64 / 2.0),
            r: 0.0,
            angle: 0.0,
        }];
    }
    if shapes.iter().any(|s| matches!(s, Solid::Poly(_))) {
        // Odd shapes are made of several, and what shows is the edge of them all together.
        let rings = shapes
            .iter()
            .filter_map(|s| s.outline(geometry::TOLERANCE).into_iter().next());
        let rings = mesh::join(rings.map(|r| r.iter().map(|&p| local(p, scene.origin)).collect()));
        let back = |p: Local| scene.origin + Point::new(p[0] as Nm, p[1] as Nm);
        shapes = vec![Solid::Poly(
            rings.iter().map(|r| r.iter().map(|&p| back(p)).collect()).collect(),
        )];
    }
    for s in &shapes {
        if let Solid::Poly(rings) = s {
            rings
                .iter()
                .flat_map(|r| geometry::edges(r))
                .for_each(|(a, b)| line(a, b, scene.origin, colour, width, 0.0, out));
        }
        out.extend(Prim::new(s, Class::Graphic, 0, scene.origin).map(|prim| Ink {
            prim,
            colour: colour as u32,
            grow: off,
            line: width,
            dash: 0.0,
        }));
    }
}

/// Things in progress, over everything else.
fn marks(all: &[Mark], ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let tone = |t: Tone| match t {
        Tone::Ink => Palette::Ink,
        Tone::Gold => Palette::Gold,
        Tone::Error => Palette::Error,
    };
    let disc = |at: Point, r: f64| Prim::new(&Solid::disc(at, r), Class::Graphic, 0, origin);
    for m in all {
        match *m {
            Mark::Line(a, b, t) => line(a, b, origin, tone(t), 1.5 * ratio, 0.0, out),
            Mark::Measure(a, b) => {
                line(a, b, origin, Palette::Gold, 1.5 * ratio, 0.0, out);
                for p in [a, b] {
                    line(p, p, origin, Palette::Gold, 6.0 * ratio, 0.0, out);
                }
            }
            Mark::Dot(p, t) => line(p, p, origin, tone(t), 7.0 * ratio, 0.0, out),
            Mark::Ring(p, r, t) => out.extend(disc(p, r as f64).map(|prim| Ink {
                prim,
                colour: tone(t) as u32,
                line: 1.5 * ratio,
                ..Default::default()
            })),
            Mark::Box { area, touching } => {
                let half = (
                    (area.max.x - area.min.x) as f64 / 2.0,
                    (area.max.y - area.min.y) as f64 / 2.0,
                );
                let c = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
                let fill = Prim::new(
                    &Solid::Box {
                        c,
                        half,
                        r: 0.0,
                        angle: 0.0,
                    },
                    Class::Graphic,
                    0,
                    origin,
                );
                out.extend(fill.map(|prim| Ink {
                    prim,
                    colour: Palette::ActionFaint as u32,
                    ..Default::default()
                }));
                let dash = if touching { 4.5 * ratio } else { 0.0 };
                geometry::edges(&geometry::corners(&area))
                    .for_each(|(a, b)| line(a, b, origin, Palette::Action, 1.2 * ratio, dash, out));
            }
        }
    }
}
