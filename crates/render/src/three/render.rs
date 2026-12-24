//! The graphics card's side of the 3D view.
//!
//! Copper, mask, printing and holes are first drawn as plain cover into channels of a picture, each at its own
//! height as the camera sees it, from the same buffers as the 2D canvas. One pass then draws the board's faces,
//! which read those channels, with parts, barrels and the cut, and a last one puts the result on the target.

use std::{collections::HashMap, num::NonZeroU64, ops::Range, slice, sync::Arc};

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use ecad_model::*;
use glam::{DAffine3, DVec3, Vec3};
use wgpu::util::DeviceExt;

use crate::{
    geo::{self, Solid},
    light::Light,
    mesh::Vertex,
    paint::{Painting, Tile},
    pick::solids,
    render::{
        Draws, GpuPainting, GpuScene as FlatGpu, Seen, Stream, array_view, buffer, globals_binding, picture,
        picture_binding, sampler_binding,
    },
    scene::{Class, Item, LIT, Prim},
    three::{
        frame::{Cover, Face, Frame, Globals, Job, Plan, Rows, Slot},
        parts::{GpuShape, Library, Progress, Shapes},
        scene::{Hole, Scene, VIA, Wall},
        shape::{Corner, LEVELS, STRAY, Shape},
        view::{Quality, View},
    },
    view::LayerMode,
};

const COVER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const HEIGHT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const PICKED: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
const SAMPLES: u32 = 4;
/// Texels along the longer side of the map of heights, and how often it is halved.
const MAP: u32 = 2048;
const HALVES: u32 = 8;
/// Places along the cut.
const ALONG: u32 = 8192;
/// Seconds the light takes to reach the far end, and for things to settle after a change, as on the 2D canvas.
const TRAVEL: f64 = 0.62;
const SETTLE: f64 = 0.055;
/// How solid parts are while a net is lit.
const GHOST: f32 = 0.28;
/// The same over results, whose colours have to stay what their scale says.
const FAINT: f32 = 0.14;

const SLOT: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Instance {
    rows: [[f32; 4]; 3],
    /// For normals. The last numbers are how solid it is, whether it is selected, and its side.
    normals: [[f32; 4]; 3],
}

/// How many sides a barrel has, as in the shader.
const SIDES: u16 = 20;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Last {
    fade: f32,
    encode: f32,
    picked: f32,
    line: f32,
    whole: [f32; 4],
}

/// A scene copied to the graphics card, with its parts as they arrive.
pub struct GpuScene {
    pub scene: Arc<Scene>,
    flat: Arc<FlatGpu>,
    face: wgpu::Buffer,
    face_indices: wgpu::Buffer,
    walls: wgpu::Buffer,
    holes: wgpu::Buffer,
    block: Arc<GpuShape>,
    shapes: Arc<Shapes>,
}

impl GpuScene {
    /// Can run on a background thread. `flat` is what the 2D canvas draws, and both share its buffers.
    pub fn new(device: &wgpu::Device, scene: Arc<Scene>, flat: Arc<FlatGpu>) -> Self {
        let vertex = wgpu::BufferUsages::VERTEX;
        let block = Shape::block([0.0; 3], [1.0; 3], [0.42, 0.44, 0.47, 1.0]);
        Self {
            face: buffer(device, &scene.face.0, vertex),
            face_indices: buffer(device, &scene.face.1, wgpu::BufferUsages::INDEX),
            walls: buffer(device, &scene.walls, vertex),
            holes: buffer(device, &scene.holes, vertex),
            block: Arc::new(GpuShape::new(device, block)),
            shapes: Arc::default(),
            scene,
            flat,
        }
    }

    /// Starts to read the parts' models in the background. The board can be drawn meanwhile, and parts appear as
    /// they arrive. `wake` runs on another thread each time there is something new to draw.
    pub fn load(&mut self, device: &wgpu::Device, library: Library, wake: impl Fn() + Send + Sync + 'static) {
        self.shapes = Shapes::load(device, library, &self.scene.models, wake);
    }

    pub fn progress(&self) -> Progress {
        self.shapes.progress()
    }

    /// How high a part stands above the face it is mounted on, in nanometres. [`Scene::faces`] has the height of that.
    /// `None` without a model, or until it is there.
    pub fn height(&self, part: u32) -> Option<f64> {
        let below = self.scene.flat.board.footprints.get(part as usize)?.side == Side::Bottom;
        let face = self.scene.stack.faces()[below as usize];
        let shapes = self.shapes();
        let own = self.scene.placed.iter().filter(|p| p.part == part);
        let shapes = own.filter_map(|p| Some((shapes.get(p.model as usize)?.as_ref()?, &p.to)));
        let heights = shapes.flat_map(|(s, to)| {
            let corners = s.shape.corners.iter();
            corners.map(|c| to.transform_point3(DVec3::from(s.shape.place(c).map(f64::from))).z)
        });
        let up = |z: f64| (if below { face - z } else { z - face }) * MM as f64;
        heights.map(up).reduce(f64::max)
    }

    /// Bytes on the graphics card, without what is shared with the 2D canvas.
    pub fn bytes(&self) -> u64 {
        let own = [&self.face, &self.face_indices, &self.walls, &self.holes].map(|b| b.size());
        let shapes = self.shapes.ready().1;
        let shapes = shapes.iter().flatten().map(|s| s.corners.size() + s.indices.size());
        own.iter().sum::<u64>() + shapes.sum::<u64>()
    }

    pub(super) fn shapes(&self) -> Vec<Option<Arc<GpuShape>>> {
        self.shapes.ready().1
    }

    pub(super) fn block(&self) -> &Arc<GpuShape> {
        &self.block
    }
}

/// A part ready to draw, but for what the view decides.
struct Standing {
    part: u32,
    side: Side,
    shape: Arc<GpuShape>,
    /// Which run of equal shapes it belongs to.
    group: usize,
    /// It stands for a part without a model.
    block: bool,
    instance: Instance,
    /// The middle in millimetres from the scene's origin, and how far it reaches.
    middle: DVec3,
    reach: f64,
}

/// Where a plain block for a part goes: over its courtyard or else its pads, from the board up.
pub(super) fn block_place(scene: &Scene, part: u32) -> Option<DAffine3> {
    let board = &scene.flat.board;
    let f = board.footprints.get(part as usize)?;
    let r = scene.flat.item_bounds(Item::Footprint(part));
    // One that names no model has nothing to stand there, such as a hole.
    if r.is_empty() || f.pads.is_empty() || f.models.is_empty() {
        return None;
    }
    let origin = scene.flat.origin;
    let [x, y] = [to_mm(r.min.x - origin.x), to_mm(r.min.y - origin.y)];
    let wide = [to_mm(r.max.x - r.min.x), to_mm(r.max.y - r.min.y)];
    let tall = (wide[0].min(wide[1]) * 0.4).clamp(0.4, 4.0);
    let [top, bottom] = scene.stack.lands();
    let z = if f.side == Side::Bottom { bottom - tall } else { top };
    Some(DAffine3::from_scale_rotation_translation(
        DVec3::new(wide[0], wide[1], tall),
        glam::DQuat::IDENTITY,
        DVec3::new(x, y, z),
    ))
}

fn standing(gpu: &GpuScene, shapes: &[Option<Arc<GpuShape>>]) -> Vec<Standing> {
    let scene = &*gpu.scene;
    let board = &scene.flat.board;
    let one = |part: u32, shape: &Arc<GpuShape>, to: &DAffine3, solid: f32, group: usize, block: bool| {
        let (min, max) = (
            Vec3::from(shape.shape.min).as_dvec3(),
            Vec3::from(shape.shape.max).as_dvec3(),
        );
        let boxed = *to * DAffine3::from_scale_rotation_translation(max - min, glam::DQuat::IDENTITY, min);
        // Across a surface directions scale the other way from places.
        let normals = to.matrix3.inverse().transpose();
        let normals = if normals.is_finite() { normals } else { to.matrix3 };
        let row = |i: usize| {
            let m = &boxed.matrix3;
            [m.x_axis[i], m.y_axis[i], m.z_axis[i], boxed.translation[i]].map(|v| v as f32)
        };
        let side = board.footprints[part as usize].side;
        let ends = [solid, 0.0, if side == Side::Bottom { -1.0 } else { 1.0 }];
        let normal = |i: usize| {
            [
                normals.x_axis[i] as f32,
                normals.y_axis[i] as f32,
                normals.z_axis[i] as f32,
                ends[i],
            ]
        };
        Standing {
            part,
            side,
            shape: shape.clone(),
            group,
            block,
            instance: Instance {
                rows: [0, 1, 2].map(row),
                normals: [0, 1, 2].map(normal),
            },
            middle: to.transform_point3((min + max) / 2.0),
            reach: (boxed.matrix3.x_axis.length_squared()
                + boxed.matrix3.y_axis.length_squared()
                + boxed.matrix3.z_axis.length_squared())
            .sqrt()
                / 2.0,
        }
    };
    let mut out: Vec<Standing> = vec![];
    let mut has = vec![false; board.footprints.len()];
    for p in &scene.placed {
        if let Some(Some(shape)) = shapes.get(p.model as usize) {
            has[p.part as usize] = true;
            out.push(one(p.part, shape, &p.to, p.opacity, p.model as usize, false));
        }
    }
    for (i, _) in has.iter().enumerate().filter(|(_, has)| !**has) {
        if let Some(to) = block_place(scene, i as u32) {
            out.push(one(i as u32, &gpu.block, &to, 1.0, usize::MAX, true));
        }
    }
    out.sort_by_key(|s| s.group);
    out
}

struct GpuLight {
    light: Arc<Light>,
    from: Option<f64>,
    prims: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    holes: Vec<Hole>,
    /// Those in view.
    shown: Stream,
    binds: [wgpu::BindGroup; 2],
}

/// Pictures as large as the canvas.
struct Room {
    size: [u32; 2],
    channels: u32,
    slots: Vec<wgpu::TextureView>,
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    picked: Option<wgpu::TextureView>,
    main: wgpu::BindGroup,
    last: wgpu::BindGroup,
}

/// Pictures of results, one for each face that shows some.
struct Paints {
    size: [u32; 2],
    views: Vec<wgpu::TextureView>,
    bind: wgpu::BindGroup,
}

/// The map of heights: a picture with its halves, for each side.
struct Map {
    key: (usize, usize, bool),
    /// Where it starts, how wide it is, and the size of a texel, in millimetres.
    min: [f32; 2],
    wide: [f32; 2],
    texel: f32,
    size: [u32; 2],
    view: wgpu::TextureView,
}

/// What marks were last made from.
type MarkedKey = (usize, Arc<Vec<Item>>, Option<Item>, bool);

/// What is selected or hovered.
struct Marked {
    key: MarkedKey,
    /// Parts drawn as such, and whether they are selected.
    parts: HashMap<u32, bool>,
    /// The rest by the copper layers it is on or else its side, whether it is selected, and its place in the marks.
    flat: Vec<(u32, Side, bool, Range<u32>)>,
}

struct Pipelines {
    face: wgpu::RenderPipeline,
    sheet: wgpu::RenderPipeline,
    wall: wgpu::RenderPipeline,
    tube: wgpu::RenderPipeline,
    lit_tube: wgpu::RenderPipeline,
    part: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    hidden: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    section: wgpu::RenderPipeline,
    picked: wgpu::RenderPipeline,
}

/// Draws views of a scene. It remembers the last one so that changes can settle softly, so keep one
/// for each canvas, and give each `draw` a `submit` of its own.
pub struct Renderer {
    encode: bool,
    cover: wgpu::RenderPipeline,
    area: wgpu::RenderPipeline,
    drill: wgpu::RenderPipeline,
    bore: wgpu::RenderPipeline,
    lit: wgpu::RenderPipeline,
    lit_area: wgpu::RenderPipeline,
    outline: wgpu::RenderPipeline,
    tile: wgpu::RenderPipeline,
    mark: wgpu::RenderPipeline,
    tall: wgpu::RenderPipeline,
    halve: wgpu::RenderPipeline,
    last: wgpu::RenderPipeline,
    /// Whole, and cut open.
    solid: [Pipelines; 2],
    globals_layout: wgpu::BindGroupLayout,
    slot_layout: wgpu::BindGroupLayout,
    main_layout: wgpu::BindGroupLayout,
    halve_layout: wgpu::BindGroupLayout,
    paints_layout: wgpu::BindGroupLayout,
    last_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For the picture, and for the rows along the cut.
    globals: [wgpu::Buffer; 2],
    binds: [wgpu::BindGroup; 2],
    slots: wgpu::Buffer,
    slot_bind: wgpu::BindGroup,
    lasts: wgpu::Buffer,
    /// Corners of a barrel, two for each side.
    around: wgpu::Buffer,
    rows: Option<(u32, wgpu::TextureView)>,
    blank: wgpu::TextureView,
    room: Option<Room>,
    map: Option<Map>,
    faces: Stream,
    /// Holes in view, and those along the cut.
    in_view: Stream,
    near_cut: Stream,
    instances: Stream,
    marks: Stream,
    marked: Option<Marked>,
    /// The scene and how many shapes it had, its parts, and how far down and up those reach in millimetres.
    standing: ((usize, usize), Vec<Standing>, [f64; 2]),
    light: Option<GpuLight>,
    lit_by: f32,
    painting: Option<GpuPainting>,
    painted_by: f32,
    paints: Option<Paints>,
    no_paints: wgpu::BindGroup,
    parts: f32,
    clock: Option<f64>,
}

fn blend(src: wgpu::BlendFactor, dst: wgpu::BlendFactor, operation: wgpu::BlendOperation) -> wgpu::BlendState {
    let one = wgpu::BlendComponent {
        src_factor: src,
        dst_factor: dst,
        operation,
    };
    wgpu::BlendState { color: one, alpha: one }
}

const PRIMS: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2, 2 => Float32, 3 => Float32, 4 => Uint32, 5 => Uint32];
const AREAS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Snorm16x2, 2 => Uint32];
const TILES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32, 2 => Unorm16x4];
const PLACES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Float32x2];
const FACES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![1 => Float32, 2 => Float32, 3 => Float32,
    4 => Uint32, 5 => Uint8x4, 6 => Uint8x4, 7 => Uint8x4, 8 => Uint8x4];
const WALLS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2];
const CORNERS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Unorm16x4, 1 => Snorm8x4, 2 => Unorm8x4];
const INSTANCES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
    6 => Float32x4, 7 => Float32x4, 8 => Float32x4];

fn layout_of<T>(
    each: wgpu::VertexStepMode,
    attributes: &[wgpu::VertexAttribute],
) -> Option<wgpu::VertexBufferLayout<'_>> {
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<T>() as u64,
        step_mode: each,
        attributes,
    })
}

/// How a pipeline treats depth. Nearer is larger.
#[derive(Clone, Copy, PartialEq)]
enum Deep {
    No,
    Write,
    Read,
    /// Only what lies exactly on what was written before.
    Same,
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
            sampler_binding(1),
            picture_binding(2, true, true),
        ]);
        let slot = globals_binding(0, size_of::<Slot>() as u64, true);
        let slot_layout = layout(&[slot]);
        let main_layout = layout(&[
            slot,
            picture_binding(1, true, true),
            picture_binding(2, true, true),
            picture_binding(3, false, false),
        ]);
        let halve_layout = layout(&[picture_binding(4, false, true)]);
        let paints_layout = layout(&[picture_binding(0, true, true)]);
        let last_layout = layout(&[
            picture_binding(5, false, true),
            picture_binding(6, false, true),
            globals_binding(7, size_of::<Last>() as u64, false),
        ]);

        let max = blend(
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::One,
            wgpu::BlendOperation::Max,
        );
        // Takes away from each channel by itself.
        let less = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::OneMinusSrc,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let pipeline = |names: [&str; 2],
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        second: &wgpu::BindGroupLayout,
                        target: Option<(wgpu::TextureFormat, Option<wgpu::BlendState>)>,
                        deep: Deep,
                        cut: bool| {
            let mut groups = vec![Some(&globals_layout), Some(second)];
            groups.extend(matches!(names[1], "face_fragment" | "sheet_fragment").then_some(Some(&paints_layout)));
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
            let strip = matches!(
                names[0],
                "cover_vertex" | "drill_vertex" | "lit_vertex" | "section_vertex" | "tile_vertex"
            );
            let constants: &[(&str, f64)] = if cut { &[("CUT", 1.0)] } else { &[] };
            let options = wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            };
            let targets = [Some(wgpu::ColorTargetState {
                format: target.map_or(PICTURE, |t| t.0),
                blend: target.and_then(|t| t.1),
                write_mask: if target.is_some() {
                    wgpu::ColorWrites::ALL
                } else {
                    wgpu::ColorWrites::empty()
                },
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(names[1]),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(names[0]),
                    compilation_options: options.clone(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: if strip {
                        wgpu::PrimitiveTopology::TriangleStrip
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: (deep != Deep::No).then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(deep == Deep::Write),
                    depth_compare: Some(if deep == Deep::Same {
                        wgpu::CompareFunction::Equal
                    } else {
                        wgpu::CompareFunction::GreaterEqual
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: if deep == Deep::No { 1 } else { SAMPLES },
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(names[1]),
                    compilation_options: options,
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::VertexStepMode::{Instance as Each, Vertex as Every};
        let prims = [layout_of::<Prim>(Each, PRIMS)];
        let areas = [layout_of::<Vertex>(Every, AREAS)];
        let holes = [layout_of::<Hole>(Each, PRIMS)];
        let places = [layout_of::<[f32; 2]>(Every, PLACES)];
        let faces = [layout_of::<[f32; 2]>(Every, PLACES), layout_of::<Face>(Each, FACES)];
        let walls = [layout_of::<Wall>(Every, WALLS)];
        let parts = [
            layout_of::<Corner>(Every, CORNERS),
            layout_of::<Instance>(Each, INSTANCES),
        ];
        let cover = Some((COVER, Some(max)));
        let solid = [false, true].map(|cut| {
            let main = |names, buffers: &[_], blend, deep| {
                pipeline(names, buffers, &main_layout, Some((PICTURE, blend)), deep, cut)
            };
            Pipelines {
                face: main(["face_vertex", "face_fragment"], &faces, Some(over), Deep::Write),
                sheet: main(["sheet_vertex", "sheet_fragment"], &faces, Some(over), Deep::Write),
                wall: main(["wall_vertex", "wall_fragment"], &walls, None, Deep::Write),
                tube: main(["tube_vertex", "tube_fragment"], &holes, None, Deep::Write),
                lit_tube: main(["lit_tube_vertex", "tube_fragment"], &holes, None, Deep::Write),
                part: main(["part_vertex", "part_fragment"], &parts, None, Deep::Write),
                glass: main(["part_vertex", "clear_fragment"], &parts, Some(over), Deep::Read),
                hidden: pipeline(
                    ["part_vertex", "hidden_fragment"],
                    &parts,
                    &main_layout,
                    None,
                    Deep::Write,
                    cut,
                ),
                ghost: main(["part_vertex", "clear_fragment"], &parts, Some(over), Deep::Same),
                section: main(["section_vertex", "section_fragment"], &[], Some(over), Deep::Write),
                picked: pipeline(
                    ["part_vertex", "picked_fragment"],
                    &parts,
                    &main_layout,
                    Some((PICKED, Some(max))),
                    Deep::No,
                    cut,
                ),
            }
        });
        let flat =
            |names, buffers: &[_], second, target| pipeline(names, buffers, second, Some(target), Deep::No, false);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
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
        let globals = [0; 2].map(|_| uniform(size_of::<Globals>() as u64));
        let slots = uniform(SLOT * 4);
        let blank = picture(device, queue, [1, 1, 1], &[0]);
        let binds =
            [0, 1].map(|i| Self::bind_globals(device, &globals_layout, &globals[i], &sampler, &array_view(&blank)));
        let around: Vec<u16> = (0..SIDES).flat_map(|i| [0, 2, 3, 0, 3, 1].map(|c| 2 * i + c)).collect();
        Self {
            encode: format.remove_srgb_suffix() == format,
            cover: flat(
                ["cover_vertex", "cover_fragment"],
                &prims,
                &slot_layout,
                (COVER, Some(max)),
            ),
            area: flat(
                ["area_vertex", "area_fragment"],
                &areas,
                &slot_layout,
                (COVER, Some(max)),
            ),
            drill: flat(
                ["drill_vertex", "cover_fragment"],
                &holes,
                &slot_layout,
                (COVER, Some(max)),
            ),
            bore: flat(
                ["drill_vertex", "cover_fragment"],
                &holes,
                &slot_layout,
                (COVER, Some(less)),
            ),
            mark: flat(
                ["cover_vertex", "cover_fragment"],
                &prims,
                &slot_layout,
                (PICKED, Some(max)),
            ),
            lit: flat(["lit_vertex", "lit_fragment"], &prims, &slot_layout, (COVER, Some(max))),
            lit_area: flat(
                ["area_vertex", "lit_area_fragment"],
                &areas,
                &slot_layout,
                (COVER, Some(max)),
            ),
            outline: pipeline(
                ["face_cover_vertex", "face_cover_fragment"],
                &places,
                &slot_layout,
                cover,
                Deep::No,
                false,
            ),
            tall: flat(
                ["tall_vertex", "tall_fragment"],
                &parts,
                &slot_layout,
                (HEIGHT, Some(max)),
            ),
            halve: flat(["whole_vertex", "half_fragment"], &[], &halve_layout, (HEIGHT, None)),
            last: flat(
                ["whole_vertex", "last_fragment"],
                &[],
                &last_layout,
                (format, Some(over)),
            ),
            tile: flat(
                ["tile_vertex", "tile_fragment"],
                &[layout_of::<Tile>(Each, TILES)],
                &main_layout,
                (COVER, Some(over)),
            ),
            solid,
            slot_bind: Self::bind_slots(device, &slot_layout, &slots),
            slots,
            lasts: uniform(size_of::<Last>() as u64),
            around: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("barrel"),
                contents: cast_slice(&around),
                usage: wgpu::BufferUsages::INDEX,
            }),
            rows: None,
            blank: blank.create_view(&Default::default()),
            room: None,
            map: None,
            faces: Stream::new(device),
            in_view: Stream::new(device),
            near_cut: Stream::new(device),
            instances: Stream::new(device),
            marks: Stream::new(device),
            marked: None,
            standing: ((0, 0), vec![], [0.0; 2]),
            light: None,
            lit_by: 0.0,
            painting: None,
            painted_by: 0.0,
            paints: None,
            no_paints: Self::bind_paints(device, &paints_layout, &blank),
            parts: 1.0,
            clock: None,
            globals_layout,
            slot_layout,
            main_layout,
            halve_layout,
            paints_layout,
            last_layout,
            sampler,
            globals,
            binds,
        }
    }

    fn bind_globals(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        field: &wgpu::TextureView,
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
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(field),
                },
            ],
        })
    }

    fn slot_resource(slots: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: slots,
            offset: 0,
            size: NonZeroU64::new(size_of::<Slot>() as u64),
        })
    }

    fn bind_slots(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, slots: &wgpu::Buffer) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: Self::slot_resource(slots),
            }],
        })
    }

    fn bind_paints(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, paints: &wgpu::Texture) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&array_view(paints)),
            }],
        })
    }

    /// Bytes of its own pictures on the graphics card. They grow with the canvas.
    pub fn bytes(&self) -> u64 {
        let map = self
            .map
            .as_ref()
            .map_or(0, |m| m.size[0] as u64 * m.size[1] as u64 * 2 * 2 * 4 / 3);
        let rows = self.rows.as_ref().map_or(0, |r| r.0 as u64 * ALONG as u64 * 4);
        let room = self.room.as_ref().map_or(0, |r| {
            let one = r.size[0] as u64 * r.size[1] as u64;
            one * (r.channels as u64 * 4 + 2 * SAMPLES as u64 * 4 + 4 + if r.picked.is_some() { 2 } else { 0 })
        });
        let paints = |p: &Paints| p.size[0] as u64 * p.size[1] as u64 * 4 * p.views.len() as u64;
        map + rows + room + self.paints.as_ref().map_or(0, paints)
    }

    fn make_room(&mut self, device: &wgpu::Device, size: [u32; 2], channels: u32, picked: bool) {
        let fits = |r: &Room| r.size == size && r.channels >= channels && (!picked || r.picked.is_some());
        if self.room.as_ref().is_some_and(fits) {
            return;
        }
        // It only ever gets more channels, or turning a net on and off would make new pictures each time.
        let old = self.room.take().filter(|r| r.size == size);
        let channels = old.as_ref().map_or(1, |r| r.channels).max(channels);
        let picked = picked || old.is_some_and(|r| r.picked.is_some());
        let texture = |format, layers, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("3D"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        // Chips that draw in tiles need no memory for what does not outlive the pass.
        let (read, brief) = (
            wgpu::TextureUsages::TEXTURE_BINDING,
            wgpu::TextureUsages::TRANSIENT_ATTACHMENT,
        );
        let slots = texture(COVER, channels, 1, read);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let layer = |i| {
            slots.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let picture = view(&texture(PICTURE, 1, 1, read));
        let picked = picked.then(|| view(&texture(PICKED, 1, 1, read)));
        let bind = |layout, entries: &[(u32, wgpu::BindingResource)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries: &entries,
            })
        };
        use wgpu::BindingResource::TextureView as Of;
        let empty = self.empty_map(device);
        let heights = self.map.as_ref().map_or(&empty, |m| &m.view);
        let rows = self.rows.as_ref().map_or(&self.blank, |r| &r.1);
        let main = bind(
            &self.main_layout,
            &[
                (0, Self::slot_resource(&self.slots)),
                (1, Of(&array_view(&slots))),
                (2, Of(heights)),
                (3, Of(rows)),
            ],
        );
        let last = bind(
            &self.last_layout,
            &[
                (5, Of(&picture)),
                (6, Of(picked.as_ref().unwrap_or(&self.blank))),
                (7, self.lasts.as_entire_binding()),
            ],
        );
        self.room = Some(Room {
            size,
            channels,
            slots: (0..channels).map(layer).collect(),
            colour: view(&texture(PICTURE, 1, SAMPLES, brief)),
            depth: view(&texture(DEPTH, 1, SAMPLES, brief)),
            picture,
            picked,
            main,
            last,
        });
    }

    fn empty_map(&self, device: &wgpu::Device) -> wgpu::TextureView {
        array_view(&map_texture(device, [1, 1], 1))
    }

    /// Moves the light and how solid parts are on by the time since the last frame. True while anything is on its way.
    fn settle(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) -> bool {
        let step = match (self.clock, view.time) {
            (Some(a), Some(b)) => (1.0 - (-(b - a).max(0.0) / SETTLE).exp()) as f32,
            _ => 1.0,
        };
        self.clock = view.time;
        let mut busy = false;
        let mut ease = |v: &mut f32, to: f32| {
            *v += (to - *v) * step;
            if (*v - to).abs() < 0.004 {
                *v = to;
            } else {
                busy = true;
            }
        };
        let lit = view.light.is_some() && view.painting.is_none();
        ease(&mut self.lit_by, if lit { 1.0 } else { 0.0 });
        ease(&mut self.painted_by, if view.painting.is_some() { 1.0 } else { 0.0 });
        let most = if view.painting.is_some() {
            FAINT
        } else if lit {
            GHOST
        } else {
            1.0
        };
        let parts = view.parts.clamp(0.0, 1.0);
        let parts = if view.mode == LayerMode::Only { 0.0 } else { parts };
        ease(&mut self.parts, parts.min(most));
        if self.lit_by == 0.0 {
            self.light = None;
        }
        if self.painted_by == 0.0 {
            (self.painting, self.paints) = (None, None);
        }
        let new = |p: &&Arc<Painting>| self.painting.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.painting, p));
        if let Some(p) = view.painting.as_ref().filter(new) {
            self.painting = Some(GpuPainting::new(device, p));
        }
        let new = |l: &&Arc<Light>| self.light.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l));
        if let Some(light) = view.light.as_ref().filter(|_| lit).filter(new) {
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
            let field = array_view(&field);
            let is_lit = |h: &&Hole| light.nets.contains(&NetId(h.net & !VIA)) && h.plating > 0.0;
            let holes: Vec<Hole> = scene.holes.iter().filter(is_lit).copied().collect();
            let vertex = wgpu::BufferUsages::VERTEX;
            self.light = Some(GpuLight {
                from: view.time,
                prims: buffer(device, &light.prims, vertex),
                vertices: buffer(device, &light.vertices, vertex),
                indices: buffer(device, &light.indices, wgpu::BufferUsages::INDEX),
                holes,
                shown: Stream::new(device),
                binds: [0, 1]
                    .map(|i| Self::bind_globals(device, &self.globals_layout, &self.globals[i], &self.sampler, &field)),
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
        // Low quality draws fewer pixels where the screen has some to spare.
        let share = if view.quality == Quality::Low && view.pixel_ratio >= 1.5 {
            2
        } else {
            1
        };
        let inner = size.map(|s| s.div_ceil(share));
        // Parts, once more when new ones have arrived.
        let key = (Arc::as_ptr(&gpu.scene) as usize, gpu.shapes.loaded() + 1);
        if self.standing.0 != key {
            let all = standing(gpu, &gpu.shapes());
            let [mut high, mut low] = scene.stack.faces();
            for s in &all {
                (low, high) = (low.min(s.middle.z - s.reach), high.max(s.middle.z + s.reach));
            }
            self.standing = (key, all, [low, high]);
        }
        let mut frame = Frame::new(scene, view, inner, share as f64, self.standing.2);
        self.write_marks(device, queue, scene, view);
        let (runs, picked_runs, instances) = self.choose(&frame, view);
        self.instances.write(device, queue, &instances);
        self.write_map(device, queue, encoder, gpu, view, &mut frame, key);
        // Shadows go as the parts that throw them do, a little sooner, as nobody could see the last of them.
        let shade = if view.quality == Quality::Low || !frame.whole {
            0.0
        } else {
            ((self.parts - GHOST) / (1.0 - GHOST)).max(0.0)
        };
        let painting = self.painting.as_ref().map(|p| p.painting.clone());
        frame.globals.more = [frame.globals.more[0], shade, front, self.lit_by.max(self.painted_by)];
        let contour = painting.as_ref().map_or(0.0, |p| p.contour);
        frame.globals.paint = [self.lit_by, self.painted_by, contour, 0.0];
        if let Some(f) = self.light.as_ref().and_then(|l| l.light.field.as_ref()) {
            let wide = f.size.map(|n| f.square as f64 * n as f64);
            let c = view.camera.centre;
            frame.globals.field = [
                ((c[0] - f.min.x as f64) / wide[0]) as f32,
                ((c[1] - f.min.y as f64) / wide[1]) as f32,
                (MM as f64 / wide[0]) as f32,
                (MM as f64 / wide[1]) as f32,
            ];
        }

        let light = self.light.as_ref().map(|l| l.light.clone());
        let plan = frame.plan(light.as_deref(), painting.as_deref());
        let rows = frame.rows(ALONG.min(device.limits().max_texture_dimension_2d), light.as_deref());
        if let Some(r) = &rows {
            frame.globals.rows = r.globals.rows;
        }
        let picked = !view.selected.is_empty() || view.hovered.is_some();
        let tubes = self.write_slots(device, queue, &plan, rows.as_ref(), &frame);
        if let Some(r) = &rows
            && self.rows.as_ref().is_none_or(|(count, _)| *count < r.count)
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cut"),
                size: wgpu::Extent3d {
                    width: r.along,
                    height: r.count,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COVER,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            self.rows = Some((r.count, texture.create_view(&Default::default())));
            self.room = None;
        }
        self.make_room(device, inner, plan.channels.div_ceil(4).max(1) as u32, picked);
        self.make_paints(device, inner, &plan, frame.pulled());
        self.faces.write(device, queue, &plan.faces);
        self.in_view.write(device, queue, &frame.holes(&scene.holes));
        if let Some(l) = &mut self.light {
            l.shown.write(device, queue, &frame.holes(&l.holes));
        }
        queue.write_buffer(&self.globals[0], 0, bytes_of(&frame.globals));
        let last = Last {
            fade: view.fade.clamp(0.0, 1.0),
            encode: self.encode as u8 as f32,
            picked: picked as u8 as f32,
            line: 2.0 * view.pixel_ratio / share as f32,
            whole: [(inner[0] * share) as f32, (inner[1] * share) as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.lasts, 0, bytes_of(&last));

        if let Some(r) = &rows {
            queue.write_buffer(&self.globals[1], 0, bytes_of(&r.globals));
            self.near_cut.write(device, queue, &r.holes);
            self.draw_rows(encoder, gpu, &frame, r, plan.jobs.len());
        }
        self.draw_slots(encoder, gpu, &frame, &plan);
        self.draw_paints(encoder, &plan, tubes);
        self.draw_main(encoder, gpu, view, &frame, &plan, &runs, tubes);
        if picked {
            self.draw_picked(encoder, view, &picked_runs, tubes);
        }
        if let Some(room) = &self.room {
            let load = if view.fade >= 1.0 {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            };
            let mut pass = begin(encoder, target, load);
            pass.set_pipeline(&self.last);
            pass.set_bind_group(0, &self.binds[0], &[]);
            pass.set_bind_group(1, &room.last, &[]);
            pass.draw(0..3, 0..1);
        }
        busy
    }

    fn globals_bind(&self, which: usize) -> &wgpu::BindGroup {
        self.light.as_ref().map_or(&self.binds[which], |l| &l.binds[which])
    }

    /// Which parts to draw, in how much detail, and then once more those that are picked out.
    /// Each run is one shape at one level, with its instances.
    fn choose(&self, frame: &Frame, view: &View) -> (Vec<Run>, Vec<Run>, Vec<Instance>) {
        let (mut runs, mut picked) = (vec![], vec![]);
        let (mut out, mut picks) = (vec![], vec![]);
        if self.parts == 0.0 {
            return (runs, picked, out);
        }
        let most = if view.quality == Quality::Low { 1.6 } else { 0.6 };
        let marked = self.marked.as_ref().map(|m| &m.parts).filter(|p| !p.is_empty());
        let mut levels: [Vec<Instance>; LEVELS] = Default::default();
        for group in self.standing.1.chunk_by(|a, b| a.group == b.group) {
            if group[0].block && !view.blocks {
                continue;
            }
            let shape = &group[0].shape;
            levels.iter_mut().for_each(Vec::clear);
            for s in group {
                let middle = s.middle + DVec3::new(0.0, 0.0, frame.lift(s.side));
                let Some(scale) = frame.sees(middle, s.reach) else {
                    continue;
                };
                // Too small to make out.
                if s.reach * 2.0 * scale < 0.8 {
                    continue;
                }
                let level = STRAY.iter().rposition(|e| *e as f64 * scale < most).unwrap_or(0);
                let mut i = s.instance;
                i.normals[0][3] *= self.parts;
                levels[level].push(i);
                if let Some(selected) = marked.and_then(|m| m.get(&s.part)) {
                    i.normals[1][3] = *selected as u8 as f32;
                    picked.push(Run {
                        shape: shape.clone(),
                        level,
                        // Their place is only known once all the others are in.
                        instances: picked.len() as u32..picked.len() as u32 + 1,
                    });
                    picks.push(i);
                }
            }
            for (level, all) in levels.iter().enumerate().filter(|(_, all)| !all.is_empty()) {
                let first = out.len() as u32;
                out.extend(all);
                runs.push(Run {
                    shape: shape.clone(),
                    level,
                    instances: first..out.len() as u32,
                });
            }
        }
        let first = out.len() as u32;
        out.append(&mut picks);
        for r in &mut picked {
            r.instances = r.instances.start + first..r.instances.end + first;
        }
        (runs, picked, out)
    }

    /// Finds what is selected or hovered: parts as they stand, and the outlines of the rest.
    fn write_marks(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let solid = self.parts > 0.0;
        // Arcs are compared by what they point to first, so this is cheap.
        let key = (self.standing.0.1, view.selected.clone(), view.hovered, solid);
        if self.marked.as_ref().is_some_and(|m| m.key == key) {
            return;
        }
        let board = &scene.flat.board;
        let all = view.selected.iter().map(|i| (*i, true));
        let hovered = view.hovered.filter(|h| !view.selected.contains(h)).map(|i| (i, false));
        let mut parts = HashMap::new();
        let mut prims: HashMap<(u32, bool, bool), Vec<Prim>> = HashMap::new();
        for (item, selected) in all.chain(hovered) {
            if let Item::Footprint(i) = item
                && solid
                && self.standing.1.iter().any(|s| s.part == i && (!s.block || view.blocks))
            {
                parts.insert(i, selected);
                continue;
            }
            let part = match item {
                Item::Footprint(i) | Item::Pad(i, _) | Item::Property(i, _) | Item::PartText(i, _) => Some(i),
                _ => None,
            };
            let below = part
                .and_then(|i| board.footprints.get(i as usize))
                .is_some_and(|f| f.side == Side::Bottom);
            let to = prims.entry((scene.flat.copper_of(item), below, selected)).or_default();
            let origin = scene.flat.origin;
            for s in solids(board, item) {
                let Solid::Poly(rings) = &s else {
                    to.extend(Prim::new(&s, Class::Graphic, 0, origin));
                    continue;
                };
                // Odd shapes show their edge.
                let line = |(a, b)| Prim::new(&Solid::Line { a, b, r: 50_000.0 }, Class::Graphic, 0, origin);
                to.extend(rings.iter().flat_map(|r| geo::edges(r)).filter_map(line));
            }
        }
        let mut list = vec![];
        let mut flat = vec![];
        for ((copper, below, selected), mut p) in prims {
            let first = list.len() as u32;
            list.append(&mut p);
            let side = if below { Side::Bottom } else { Side::Top };
            flat.push((copper, side, selected, first..list.len() as u32));
        }
        self.marks.write(device, queue, &list);
        self.marked = Some(Marked { key, parts, flat });
    }

    /// Draws how high parts stand above each side of the board, which gives their soft shadows.
    #[allow(clippy::too_many_arguments)]
    fn write_map(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        frame: &mut Frame,
        key: (usize, usize),
    ) {
        let key = (key.0, key.1, view.blocks);
        if self.map.as_ref().is_none_or(|m| m.key != key) {
            let r = gpu.scene.flat.outline;
            let origin = gpu.scene.flat.origin;
            const EDGE: f64 = 4.0;
            let min = [to_mm(r.min.x - origin.x) - EDGE, to_mm(r.min.y - origin.y) - EDGE];
            let wide = [
                to_mm(r.max.x - r.min.x) + 2.0 * EDGE,
                to_mm(r.max.y - r.min.y) + 2.0 * EDGE,
            ];
            let texel = (wide[0].max(wide[1]) / MAP as f64).max(0.04);
            let size = wide.map(|w| {
                ((w / texel).ceil() as u32)
                    .next_multiple_of(1 << (HALVES - 1))
                    .max(1 << HALVES)
            });
            let map = map_texture(device, size, HALVES);
            let view_of = |layer, level| {
                map.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            };
            // It is drawn with globals of its own, long before the frame's are written.
            let mut globals = frame.globals;
            globals.map = [
                min[0] as f32,
                min[1] as f32,
                (1.0 / wide[0]) as f32,
                (1.0 / wide[1]) as f32,
            ];
            globals.lift = [0.0; 4];
            let [top, bottom] = gpu.scene.stack.faces();
            (globals.faces[0], globals.faces[1]) = (top as f32, bottom as f32);
            let own = buffer(device, &[globals], wgpu::BufferUsages::UNIFORM);
            let field = array_view(&picture(device, queue, [1, 1, 1], &[0]));
            let bind = Self::bind_globals(device, &self.globals_layout, &own, &self.sampler, &field);
            let mut slots = vec![0u8; 2 * SLOT as usize];
            for (i, z) in [1.0, -1.0].into_iter().enumerate() {
                let slot = Slot {
                    z,
                    ..Default::default()
                };
                slots[i * SLOT as usize..][..size_of::<Slot>()].copy_from_slice(bytes_of(&slot));
            }
            let slots = buffer(device, &slots, wgpu::BufferUsages::UNIFORM);
            let slots = Self::bind_slots(device, &self.slot_layout, &slots);
            let all: Vec<Instance> = self.standing.1.iter().map(|s| s.instance).collect();
            let instances = buffer(device, &all, wgpu::BufferUsages::VERTEX);
            for layer in 0..2 {
                {
                    let mut pass = begin(
                        encoder,
                        &view_of(layer, 0),
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    );
                    pass.set_pipeline(&self.tall);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.set_bind_group(1, &slots, &[layer * SLOT as u32]);
                    pass.set_vertex_buffer(1, instances.slice(..));
                    let mut first = 0;
                    for group in self.standing.1.chunk_by(|a, b| a.group == b.group) {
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
                for level in 1..HALVES {
                    let from = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.halve_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(&view_of(layer, level - 1)),
                        }],
                    });
                    let mut pass = begin(
                        encoder,
                        &view_of(layer, level),
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    );
                    pass.set_pipeline(&self.halve);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.set_bind_group(1, &from, &[]);
                    pass.draw(0..3, 0..1);
                }
            }
            self.map = Some(Map {
                key,
                min: min.map(|v| v as f32),
                wide: wide.map(|v| v as f32),
                texel: (wide[0] / size[0] as f64) as f32,
                size,
                view: array_view(&map),
            });
            self.room = None;
        }
        if let Some(m) = &self.map {
            frame.globals.map = [m.min[0], m.min[1], 1.0 / m.wide[0], 1.0 / m.wide[1]];
            frame.globals.more[0] = m.texel;
        }
    }

    /// Writes what every job goes by. Returns the place of what barrels go by, and marks and results follow that.
    fn write_slots(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        plan: &Plan,
        rows: Option<&Rows>,
        frame: &Frame,
    ) -> usize {
        let jobs = |jobs: &[Job]| jobs.iter().map(|j| j.1).collect::<Vec<_>>();
        let mut all = jobs(&plan.jobs);
        all.extend(rows.iter().flat_map(|r| jobs(&r.jobs)));
        let tubes = all.len();
        all.push(frame.tubes());
        for (copper, side, selected, _) in self.marked.iter().flat_map(|m| &m.flat) {
            all.push(Slot {
                paint: if *selected {
                    [1.0, 0.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0, 0.0]
                },
                kinds: [1.0; 8],
                z: frame.mark_height(*copper, *side),
                ..Default::default()
            });
        }
        all.extend(plan.paints.iter().flat_map(|p| &p.runs).map(|r| r.0));
        let mut bytes = vec![0u8; all.len() * SLOT as usize];
        for (to, slot) in bytes.chunks_mut(SLOT as usize).zip(&all) {
            to[..size_of::<Slot>()].copy_from_slice(bytes_of(slot));
        }
        if bytes.len() as u64 > self.slots.size() {
            self.slots = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (bytes.len() as u64).next_power_of_two(),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.slot_bind = Self::bind_slots(device, &self.slot_layout, &self.slots);
            self.room = None;
        }
        queue.write_buffer(&self.slots, 0, &bytes);
        tubes
    }

    /// Draws one thing into the channel or row that is bound.
    #[allow(clippy::too_many_arguments)]
    fn cover(
        &self,
        pass: &mut wgpu::RenderPass,
        gpu: &GpuScene,
        frame: &Frame,
        seen: &Seen,
        holes: (&wgpu::Buffer, u32),
        slot: &Slot,
        what: &Cover,
    ) {
        let detail = frame.detail[(slot.hard > 0.0) as usize];
        let (scene, flat) = (&gpu.scene.flat, &*gpu.flat);
        let areas =
            |pass: &mut wgpu::RenderPass, vertices: &wgpu::Buffer, indices: &wgpu::Buffer, runs: &[Range<u32>]| {
                if !runs.is_empty() {
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    runs.iter().for_each(|r| pass.draw_indexed(r.clone(), 0, 0..1));
                }
            };
        match what {
            Cover::Layer(l) => {
                let Draws { prims, corners } = seen.layer(scene, *l, detail, true);
                pass.set_pipeline(&self.area);
                areas(pass, &flat.vertices, &flat.indices, &corners);
                pass.set_pipeline(&self.cover);
                pass.set_vertex_buffer(0, flat.prims.slice(..));
                prims.iter().for_each(|r| pass.draw(0..4, r.clone()));
            }
            Cover::Holes | Cover::Bore => {
                pass.set_pipeline(if matches!(what, Cover::Bore) {
                    &self.bore
                } else {
                    &self.drill
                });
                pass.set_vertex_buffer(0, holes.0.slice(..));
                pass.draw(0..4, 0..holes.1);
            }
            Cover::LitHoles => {
                let Some(light) = &self.light else { return };
                pass.set_pipeline(&self.drill);
                pass.set_vertex_buffer(0, light.shown.buffer.slice(..));
                pass.draw(0..4, 0..light.shown.len);
            }
            Cover::Lit(layer, bit) | Cover::Painted(layer, bit) => {
                let (light, painting) = (self.light.as_ref(), self.painting.as_ref());
                let own = if matches!(what, Cover::Lit(..)) {
                    light.map(|l| (&*l.light, &l.prims, &l.vertices, &l.indices))
                } else {
                    painting.map(|p| (&p.painting.net, &p.prims, &p.vertices, &p.indices))
                };
                let Some((l, own_prims, own_vertices, own_indices)) = own else {
                    return;
                };
                let fills = || l.fills.iter().map(|&f| &scene.fills[f]).filter(|f| f.layer == *layer);
                let shown = seen.areas(scene, layer.0 as usize, detail);
                // What both the net and the view have. Runs go up, so only a few need a look.
                let both = |all: &[Range<u32>], own: &Range<u32>| -> Vec<Range<u32>> {
                    let first = all.partition_point(|r| r.end <= own.start);
                    let part = all[first..].iter().take_while(|r| r.start < own.end);
                    part.map(|r| r.start.max(own.start)..r.end.min(own.end)).collect()
                };
                pass.set_pipeline(&self.lit_area);
                let meshes: Vec<_> = fills().flat_map(|f| both(&shown.corners, &f.mesh[detail])).collect();
                areas(pass, &flat.vertices, &flat.indices, &meshes);
                if !l.indices.is_empty() {
                    // shortcut: lit pads of odd shapes show on every layer, as on the 2D canvas
                    areas(
                        pass,
                        own_vertices,
                        own_indices,
                        slice::from_ref(&(0..l.indices.len() as u32)),
                    );
                }
                pass.set_pipeline(&self.lit);
                pass.set_vertex_buffer(0, flat.prims.slice(..));
                for f in fills().filter(|_| slot.hard == 0.0) {
                    let edges = both(&shown.prims, &f.edges[detail]);
                    edges.into_iter().for_each(|r| pass.draw(0..4, r));
                }
                pass.set_vertex_buffer(0, own_prims.slice(..));
                for r in l
                    .runs
                    .iter()
                    .filter(|r| r.1 & bit != 0 && (r.0 == LIT || r.0 == layer.0 as usize))
                {
                    pass.draw(0..4, r.2.clone());
                }
            }
            Cover::Face => {
                pass.set_pipeline(&self.outline);
                areas(
                    pass,
                    &gpu.face,
                    &gpu.face_indices,
                    slice::from_ref(&(0..gpu.scene.face.1.len() as u32)),
                );
            }
        }
    }

    fn draw_slots(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame, plan: &Plan) {
        let Some(room) = &self.room else { return };
        for (i, target) in room.slots.iter().enumerate().take(plan.channels.div_ceil(4)) {
            let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            pass.set_bind_group(0, self.globals_bind(0), &[]);
            let holes = (&self.in_view.buffer, self.in_view.len);
            for (k, (_, slot, what)) in plan.jobs.iter().enumerate().filter(|(_, s)| s.0 == i) {
                let [w, h] = room.size.map(|s| s as f32 / (1.0 + slot.coarse));
                pass.set_viewport(0.0, 0.0, w, h, 0.0, 1.0);
                pass.set_bind_group(1, &self.slot_bind, &[(k as u64 * SLOT) as u32]);
                what.iter()
                    .for_each(|w| self.cover(&mut pass, gpu, frame, &frame.seen, holes, slot, w));
            }
        }
    }

    /// Results at half the size once several layers show at once, as each needs a picture.
    fn make_paints(&mut self, device: &wgpu::Device, size: [u32; 2], plan: &Plan, half: bool) {
        let size = if half { size.map(|s| s.div_ceil(2)) } else { size };
        let fits = |p: &Paints| p.size == size && p.views.len() >= plan.paints.len();
        if plan.paints.is_empty() || self.paints.as_ref().is_some_and(fits) {
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("results"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: plan.paints.len() as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COVER,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let layer = |i| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        self.paints = Some(Paints {
            size,
            views: (0..plan.paints.len()).map(layer).collect(),
            bind: Self::bind_paints(device, &self.paints_layout, &texture),
        });
    }

    fn draw_paints(&self, encoder: &mut wgpu::CommandEncoder, plan: &Plan, tubes: usize) {
        let (Some(room), Some(paints), Some(on)) = (&self.room, &self.paints, &self.painting) else {
            return;
        };
        let mut at = tubes + 1 + self.marked.as_ref().map_or(0, |m| m.flat.len());
        for (p, target) in plan.paints.iter().zip(&paints.views) {
            let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            pass.set_pipeline(&self.tile);
            pass.set_bind_group(0, &self.binds[0], &[]);
            pass.set_vertex_buffer(0, on.tiles.slice(..));
            for (_, run) in &p.runs {
                pass.set_bind_group(1, &room.main, &[(at as u64 * SLOT) as u32]);
                pass.draw(0..4, run.clone());
                at += 1;
            }
        }
    }

    /// `first` is the place of the first row's slot.
    fn draw_rows(&self, encoder: &mut wgpu::CommandEncoder, gpu: &GpuScene, frame: &Frame, r: &Rows, first: usize) {
        let Some((_, rows)) = &self.rows else { return };
        let mut pass = begin(encoder, rows, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        pass.set_bind_group(0, self.globals_bind(1), &[]);
        let holes = (&self.near_cut.buffer, self.near_cut.len);
        for (k, (row, slot, what)) in r.jobs.iter().enumerate() {
            pass.set_viewport(0.0, *row as f32, r.along as f32, 1.0, 0.0, 1.0);
            pass.set_bind_group(1, &self.slot_bind, &[((first + k) as u64 * SLOT) as u32]);
            what.iter()
                .for_each(|w| self.cover(&mut pass, gpu, frame, &r.seen, holes, slot, w));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_main(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        frame: &Frame,
        plan: &Plan,
        runs: &[Run],
        tubes: usize,
    ) {
        let Some(room) = &self.room else { return };
        let [r, g, b, _] = frame.globals.ground.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("3D"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &room.colour,
                depth_slice: None,
                resolve_target: Some(&room.picture),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &room.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let cut = view.cut.is_some() && view.mode != LayerMode::Only;
        let pipes = &self.solid[cut as usize];
        pass.set_bind_group(0, self.globals_bind(0), &[]);
        pass.set_bind_group(1, &room.main, &[(tubes as u64 * SLOT) as u32]);
        let shapes = |pass: &mut wgpu::RenderPass, clear: bool| {
            pass.set_vertex_buffer(1, self.instances.buffer.slice(..));
            for r in runs {
                let part = r.shape.shape.levels[r.level][clear as usize].clone();
                if !part.is_empty() {
                    pass.set_vertex_buffer(0, r.shape.corners.slice(..));
                    pass.set_index_buffer(r.shape.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(part, 0, r.instances.clone());
                }
            }
        };
        let solid = self.parts >= 0.995;
        if solid {
            pass.set_pipeline(&pipes.part);
            shapes(&mut pass, false);
        }
        if frame.whole {
            pass.set_pipeline(&pipes.wall);
            pass.set_vertex_buffer(0, gpu.walls.slice(..));
            pass.draw(0..gpu.scene.walls.len() as u32, 0..1);
        }
        if frame.barrels {
            pass.set_index_buffer(self.around.slice(..), wgpu::IndexFormat::Uint16);
            pass.set_pipeline(&pipes.tube);
            let (holes, count) = if frame.whole {
                (&gpu.holes, gpu.scene.open)
            } else {
                (&self.in_view.buffer, self.in_view.len)
            };
            pass.set_vertex_buffer(0, holes.slice(..));
            pass.draw_indexed(0..6 * SIDES as u32, 0, 0..count);
            if cut && frame.whole {
                // Vias are covered, so they only show where the cut opens them.
                pass.set_vertex_buffer(0, self.near_cut.buffer.slice(..));
                pass.draw_indexed(0..6 * SIDES as u32, 0, 0..self.near_cut.len);
            }
            if let Some(light) = &self.light {
                pass.set_pipeline(&pipes.lit_tube);
                pass.set_vertex_buffer(0, light.shown.buffer.slice(..));
                pass.draw_indexed(0..6 * SIDES as u32, 0, 0..light.shown.len);
            }
        }
        if cut {
            pass.set_pipeline(&pipes.section);
            pass.draw(0..4, 0..1);
        }
        let sheets = frame.globals.counts[2] >= 1.0;
        pass.set_pipeline(if sheets { &pipes.sheet } else { &pipes.face });
        pass.set_bind_group(2, self.paints.as_ref().map_or(&self.no_paints, |p| &p.bind), &[]);
        pass.set_vertex_buffer(0, gpu.face.slice(..));
        pass.set_vertex_buffer(1, self.faces.buffer.slice(..));
        pass.set_index_buffer(gpu.face_indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..gpu.scene.face.1.len() as u32, 0, 0..plan.faces.len() as u32);
        if solid {
            pass.set_pipeline(&pipes.glass);
            shapes(&mut pass, true);
        } else if self.parts > 0.0 {
            // Only the nearest surface of each part shows, or its insides would make a muddle.
            pass.set_pipeline(&pipes.hidden);
            shapes(&mut pass, false);
            pass.set_pipeline(&pipes.ghost);
            shapes(&mut pass, false);
        }
    }

    /// Draws what is selected or hovered as plain cover, whatever stands in front of it.
    fn draw_picked(&self, encoder: &mut wgpu::CommandEncoder, view: &View, runs: &[Run], tubes: usize) {
        let Some(room) = &self.room else { return };
        let Some(target) = &room.picked else { return };
        let mut pass = begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        pass.set_bind_group(0, self.globals_bind(0), &[]);
        pass.set_pipeline(&self.mark);
        pass.set_vertex_buffer(0, self.marks.buffer.slice(..));
        for (i, (.., run)) in self.marked.iter().flat_map(|m| &m.flat).enumerate() {
            pass.set_bind_group(1, &self.slot_bind, &[((tubes + 1 + i) as u64 * SLOT) as u32]);
            pass.draw(0..4, run.clone());
        }
        pass.set_pipeline(&self.solid[view.cut.is_some() as usize].picked);
        pass.set_bind_group(1, &room.main, &[(tubes as u64 * SLOT) as u32]);
        pass.set_vertex_buffer(1, self.instances.buffer.slice(..));
        for r in runs {
            pass.set_vertex_buffer(0, r.shape.corners.slice(..));
            pass.set_index_buffer(r.shape.indices.slice(..), wgpu::IndexFormat::Uint32);
            for part in r.shape.shape.levels[r.level].iter().filter(|p| !p.is_empty()) {
                pass.draw_indexed(part.clone(), 0, r.instances.clone());
            }
        }
    }
}

fn map_texture(device: &wgpu::Device, size: [u32; 2], levels: u32) -> wgpu::Texture {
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

/// Shapes of one kind at one level of detail.
struct Run {
    shape: Arc<GpuShape>,
    level: usize,
    instances: Range<u32>,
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
