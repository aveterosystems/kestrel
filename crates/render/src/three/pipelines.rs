//! The programs the 3D view runs on the graphics card, and the shapes of what they read.
//!
//! The system compiles each one the first time it sees it, which takes a tenth of a second or more. It works on
//! several at once, so they are all made side by side.

use std::{panic::resume_unwind, thread};

use wgpu::VertexStepMode::{Instance as Each, Vertex as Every};

use crate::{
    flat::prims::{Prim, Tile},
    gpu::{globals_binding, picture_binding, sampler_binding},
    mesh::Vertex,
    three::{
        frame::{Face, Globals, Slot},
        render::{Instance, Last},
        scene::{Hole, Wall},
        shape::Corner,
    },
};

pub(super) const COVER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(super) const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub(super) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub(super) const HEIGHT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
pub(super) const PICKED: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
pub(super) const SAMPLES: u32 = 4;

pub(crate) const SHADER: &str = include_str!("shader.wgsl");

/// What each group of bindings holds.
pub(super) struct Layouts {
    pub globals: wgpu::BindGroupLayout,
    pub slot: wgpu::BindGroupLayout,
    pub main: wgpu::BindGroupLayout,
    pub halve: wgpu::BindGroupLayout,
    pub paints: wgpu::BindGroupLayout,
    pub last: wgpu::BindGroupLayout,
}

impl Layouts {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let slot = globals_binding(0, size_of::<Slot>() as u64, true);
        Self {
            globals: layout(&[
                globals_binding(0, size_of::<Globals>() as u64, false),
                sampler_binding(1),
                picture_binding(2, true, true),
            ]),
            slot: layout(&[slot]),
            main: layout(&[
                slot,
                picture_binding(1, true, true),
                picture_binding(2, true, true),
                picture_binding(3, false, false),
            ]),
            halve: layout(&[picture_binding(4, false, true)]),
            paints: layout(&[picture_binding(0, true, true)]),
            last: layout(&[
                picture_binding(5, false, true),
                picture_binding(6, false, true),
                globals_binding(7, size_of::<Last>() as u64, false),
            ]),
        }
    }
}

/// Those that draw into the channels, the maps and the target.
pub(super) struct Pipelines {
    pub cover: wgpu::RenderPipeline,
    pub area: wgpu::RenderPipeline,
    pub drill: wgpu::RenderPipeline,
    pub bore: wgpu::RenderPipeline,
    pub mark: wgpu::RenderPipeline,
    pub lit: wgpu::RenderPipeline,
    pub lit_area: wgpu::RenderPipeline,
    pub outline: wgpu::RenderPipeline,
    pub tall: wgpu::RenderPipeline,
    pub halve: wgpu::RenderPipeline,
    pub last: wgpu::RenderPipeline,
    pub tile: wgpu::RenderPipeline,
    /// Whole, and cut open.
    pub solid: [Solid; 2],
}

/// Those that draw the board and its parts with depth.
pub(super) struct Solid {
    pub face: wgpu::RenderPipeline,
    pub sheet: wgpu::RenderPipeline,
    pub wall: wgpu::RenderPipeline,
    pub tube: wgpu::RenderPipeline,
    pub lit_tube: wgpu::RenderPipeline,
    pub part: wgpu::RenderPipeline,
    pub glass: wgpu::RenderPipeline,
    pub hidden: wgpu::RenderPipeline,
    pub ghost: wgpu::RenderPipeline,
    pub section: wgpu::RenderPipeline,
    pub picked: wgpu::RenderPipeline,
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

type Buffer = Option<wgpu::VertexBufferLayout<'static>>;

const fn buffer<T>(step_mode: wgpu::VertexStepMode, attributes: &'static [wgpu::VertexAttribute]) -> Buffer {
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<T>() as u64,
        step_mode,
        attributes,
    })
}

const PRIM: &[Buffer] = &[buffer::<Prim>(Each, PRIMS)];
const AREA: &[Buffer] = &[buffer::<Vertex>(Every, AREAS)];
const HOLE: &[Buffer] = &[buffer::<Hole>(Each, PRIMS)];
const TILE: &[Buffer] = &[buffer::<Tile>(Each, TILES)];
const PLACE: &[Buffer] = &[buffer::<[f32; 2]>(Every, PLACES)];
const FACE: &[Buffer] = &[buffer::<[f32; 2]>(Every, PLACES), buffer::<Face>(Each, FACES)];
const WALL: &[Buffer] = &[buffer::<Wall>(Every, WALLS)];
const PART: &[Buffer] = &[buffer::<Corner>(Every, CORNERS), buffer::<Instance>(Each, INSTANCES)];

/// How a pipeline treats depth. Nearer is larger.
#[derive(Clone, Copy, PartialEq)]
enum Deep {
    No,
    Write,
    Read,
    /// Only what lies exactly on what was written before.
    Same,
}

const OVER: Option<wgpu::BlendState> = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
/// Keeps the larger of each channel.
const MOST: Option<wgpu::BlendState> = blend(
    wgpu::BlendFactor::One,
    [wgpu::BlendFactor::One; 2],
    wgpu::BlendOperation::Max,
);
/// Takes away from each channel by itself.
const LESS: Option<wgpu::BlendState> = blend(
    wgpu::BlendFactor::Zero,
    [wgpu::BlendFactor::OneMinusSrc, wgpu::BlendFactor::OneMinusSrcAlpha],
    wgpu::BlendOperation::Add,
);

const fn blend(
    src_factor: wgpu::BlendFactor,
    dst: [wgpu::BlendFactor; 2],
    operation: wgpu::BlendOperation,
) -> Option<wgpu::BlendState> {
    let [color, alpha] = dst;
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor,
            dst_factor: color,
            operation,
        },
        alpha: wgpu::BlendComponent {
            src_factor,
            dst_factor: alpha,
            operation,
        },
    })
}

/// What one pipeline is made of.
struct Recipe<'a> {
    vertex: &'a str,
    fragment: &'a str,
    buffers: &'static [Buffer],
    /// The groups after the first.
    groups: &'a [&'a wgpu::BindGroupLayout],
    /// `None` only writes depth.
    target: Option<(wgpu::TextureFormat, Option<wgpu::BlendState>)>,
    deep: Deep,
    cut: bool,
}

impl Pipelines {
    /// `format` is that of the textures the view goes to in the end.
    pub fn new(device: &wgpu::Device, layouts: &Layouts, format: wgpu::TextureFormat) -> Self {
        let kit = Kit {
            device,
            module: &device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            }),
            layouts,
        };
        thread::scope(|scope| {
            let solid = [false, true].map(|cut| scope.spawn(move || Solid::new(kit, cut)));
            let flat = Self::flat(kit, format);
            let [
                cover,
                area,
                drill,
                bore,
                mark,
                lit,
                lit_area,
                outline,
                tall,
                halve,
                last,
                tile,
            ] = flat;
            Self {
                cover,
                area,
                drill,
                bore,
                mark,
                lit,
                lit_area,
                outline,
                tall,
                halve,
                last,
                tile,
                solid: solid.map(joined),
            }
        })
    }

    fn flat(kit: Kit, format: wgpu::TextureFormat) -> [wgpu::RenderPipeline; 12] {
        let Layouts {
            slot,
            main,
            halve,
            last,
            ..
        } = kit.layouts;
        let slot = &[slot];
        let flat = |[vertex, fragment]: [_; 2], buffers, groups, format, blend| Recipe {
            vertex,
            fragment,
            buffers,
            groups,
            target: Some((format, blend)),
            deep: Deep::No,
            cut: false,
        };
        kit.together([
            flat(["cover_vertex", "cover_fragment"], PRIM, slot, COVER, MOST),
            flat(["area_vertex", "area_fragment"], AREA, slot, COVER, MOST),
            flat(["drill_vertex", "cover_fragment"], HOLE, slot, COVER, MOST),
            flat(["drill_vertex", "cover_fragment"], HOLE, slot, COVER, LESS),
            flat(["cover_vertex", "cover_fragment"], PRIM, slot, PICKED, MOST),
            flat(["lit_vertex", "lit_fragment"], PRIM, slot, COVER, MOST),
            flat(["area_vertex", "lit_area_fragment"], AREA, slot, COVER, MOST),
            flat(["face_cover_vertex", "face_cover_fragment"], PLACE, slot, COVER, MOST),
            flat(["tall_vertex", "tall_fragment"], PART, slot, HEIGHT, MOST),
            flat(["whole_vertex", "half_fragment"], &[], &[halve], HEIGHT, None),
            flat(["whole_vertex", "last_fragment"], &[], &[last], format, OVER),
            flat(["tile_vertex", "tile_fragment"], TILE, &[main], COVER, OVER),
        ])
    }
}

impl Solid {
    fn new(kit: Kit, cut: bool) -> Self {
        let groups = &[&kit.layouts.main];
        let painted = &[&kit.layouts.main, &kit.layouts.paints];
        let solid = |[vertex, fragment]: [_; 2], buffers, blend, deep| Recipe {
            vertex,
            fragment,
            buffers,
            groups,
            target: Some((PICTURE, blend)),
            deep,
            cut,
        };
        let [
            face,
            sheet,
            wall,
            tube,
            lit_tube,
            part,
            glass,
            hidden,
            ghost,
            section,
            picked,
        ] = kit.together([
            Recipe {
                groups: painted,
                ..solid(["face_vertex", "face_fragment"], FACE, OVER, Deep::Write)
            },
            Recipe {
                groups: painted,
                ..solid(["sheet_vertex", "sheet_fragment"], FACE, OVER, Deep::Write)
            },
            solid(["wall_vertex", "wall_fragment"], WALL, None, Deep::Write),
            solid(["tube_vertex", "tube_fragment"], HOLE, None, Deep::Write),
            solid(["lit_tube_vertex", "tube_fragment"], HOLE, None, Deep::Write),
            solid(["part_vertex", "part_fragment"], PART, None, Deep::Write),
            solid(["part_vertex", "clear_fragment"], PART, OVER, Deep::Read),
            Recipe {
                target: None,
                ..solid(["part_vertex", "hidden_fragment"], PART, None, Deep::Write)
            },
            solid(["part_vertex", "clear_fragment"], PART, OVER, Deep::Same),
            solid(["section_vertex", "section_fragment"], &[], OVER, Deep::Write),
            Recipe {
                target: Some((PICKED, MOST)),
                ..solid(["part_vertex", "picked_fragment"], PART, None, Deep::No)
            },
        ]);
        Self {
            face,
            sheet,
            wall,
            tube,
            lit_tube,
            part,
            glass,
            hidden,
            ghost,
            section,
            picked,
        }
    }
}

/// What every pipeline is made with.
#[derive(Clone, Copy)]
struct Kit<'a> {
    device: &'a wgpu::Device,
    module: &'a wgpu::ShaderModule,
    layouts: &'a Layouts,
}

impl Kit<'_> {
    /// Each on a thread of its own, which does little but wait for the system's compiler.
    fn together<const N: usize>(self, recipes: [Recipe; N]) -> [wgpu::RenderPipeline; N] {
        thread::scope(|scope| recipes.map(|recipe| scope.spawn(move || self.make(recipe))).map(joined))
    }

    fn make(self, recipe: Recipe) -> wgpu::RenderPipeline {
        let groups: Vec<_> = [&self.layouts.globals]
            .into_iter()
            .chain(recipe.groups.iter().copied())
            .map(Some)
            .collect();
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let strip = matches!(
            recipe.vertex,
            "cover_vertex" | "drill_vertex" | "lit_vertex" | "section_vertex" | "tile_vertex"
        );
        let options = wgpu::PipelineCompilationOptions {
            constants: if recipe.cut { &[("CUT", 1.0)] } else { &[] },
            ..Default::default()
        };
        let (format, blend) = recipe.target.unwrap_or((PICTURE, None));
        let targets = [Some(wgpu::ColorTargetState {
            format,
            blend,
            write_mask: if recipe.target.is_some() {
                wgpu::ColorWrites::ALL
            } else {
                wgpu::ColorWrites::empty()
            },
        })];
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(recipe.fragment),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(recipe.vertex),
                compilation_options: options.clone(),
                buffers: recipe.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: if strip {
                    wgpu::PrimitiveTopology::TriangleStrip
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                ..Default::default()
            },
            depth_stencil: depth_of(recipe.deep),
            multisample: wgpu::MultisampleState {
                count: if recipe.deep == Deep::No { 1 } else { SAMPLES },
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: self.module,
                entry_point: Some(recipe.fragment),
                compilation_options: options,
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

fn depth_of(deep: Deep) -> Option<wgpu::DepthStencilState> {
    (deep != Deep::No).then(|| wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(deep == Deep::Write),
        depth_compare: Some(if deep == Deep::Same {
            wgpu::CompareFunction::Equal
        } else {
            wgpu::CompareFunction::GreaterEqual
        }),
        stencil: Default::default(),
        bias: Default::default(),
    })
}

/// A panic on a helping thread goes on in the one that waits for it.
fn joined<T>(thread: thread::ScopedJoinHandle<T>) -> T {
    thread.join().unwrap_or_else(|panic| resume_unwind(panic))
}
