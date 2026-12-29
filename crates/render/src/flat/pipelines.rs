//! The programs that draw boards and sheets from straight above, and the shapes of what they read.

use wgpu::VertexStepMode::{Instance as Each, Vertex as Every};

use super::{
    Letter,
    composite::Composite,
    globals::Globals,
    prims::{Ink, Prim, Tile},
};
use crate::{
    gpu::{globals_binding, numbers_binding, picture_binding, sampler_binding, together},
    mesh::{Local, Vertex},
};

/// The format of the masks that layers are drawn into first.
pub(crate) const MASK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub(crate) const SHADER: &str = concat!(
    include_str!("shaders/solids.wgsl"),
    include_str!("shaders/masks.wgsl"),
    include_str!("shaders/styles.wgsl"),
    include_str!("shaders/inks.wgsl"),
    include_str!("shaders/outlines.wgsl"),
    include_str!("shaders/pages.wgsl"),
    include_str!("shaders/pictures.wgsl"),
    include_str!("shaders/letters.wgsl"),
    include_str!("shaders/layers.wgsl"),
    include_str!("shaders/shading.wgsl"),
    include_str!("shaders/trace.wgsl"),
    include_str!("shaders/paint.wgsl"),
);

/// What each group of bindings holds.
pub(crate) struct Layouts {
    pub globals: wgpu::BindGroupLayout,
    pub letters: wgpu::BindGroupLayout,
    pub outlines: wgpu::BindGroupLayout,
    pub composite: wgpu::BindGroupLayout,
}

impl Layouts {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        Self {
            globals: layout(&[
                globals_binding(0, size_of::<Globals>() as u64, false),
                picture_binding(1, true, true),
                sampler_binding(2),
                picture_binding(3, false, false),
            ]),
            letters: layout(&[picture_binding(0, false, true), sampler_binding(1)]),
            outlines: layout(&[numbers_binding(0)]),
            composite: layout(&[
                globals_binding(0, size_of::<Composite>() as u64, true),
                picture_binding(1, false, false),
                picture_binding(2, false, false),
                picture_binding(3, false, false),
                picture_binding(4, false, false),
                picture_binding(5, false, false),
                picture_binding(6, false, false),
                picture_binding(7, false, false),
                picture_binding(8, false, false),
            ]),
        }
    }
}

pub(crate) struct Pipelines {
    /// Solids and filled areas of a layer, as plain strength.
    pub plain: Solids,
    /// The same for lit copper, and the glow round it.
    pub lit: Solids,
    pub glow: wgpu::RenderPipeline,
    /// Plain and lit copper in the colours of its nets.
    pub tint: Solids,
    pub lit_tint: Solids,
    /// Marks and letters in one colour.
    pub ink: wgpu::RenderPipeline,
    pub letter: wgpu::RenderPipeline,
    /// Solids and filled areas of a schematic sheet.
    pub page: wgpu::RenderPipeline,
    pub page_area: wgpu::RenderPipeline,
    /// A picture from a file on a sheet.
    pub picture: wgpu::RenderPipeline,
    /// Puts the masks together.
    pub composite: wgpu::RenderPipeline,
    /// The room that things ask a track to leave: into a mask, and that mask onto the picture.
    pub shade: Solids,
    pub shading: wgpu::RenderPipeline,
    /// The line round a whole net, in the same two steps.
    pub trace: Solids,
    pub tracing: wgpu::RenderPipeline,
    /// Results, seen through a mask.
    pub paint: wgpu::RenderPipeline,
}

/// The programs for all that one layer has.
pub(crate) struct Solids {
    pub prims: wgpu::RenderPipeline,
    pub areas: wgpu::RenderPipeline,
}

const PRIMS: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2, 2 => Float32, 3 => Float32, 4 => Uint32, 5 => Uint32];
const INKS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2, 2 => Float32,
    3 => Float32, 4 => Uint32, 5 => Uint32, 6 => Uint32, 7 => Float32, 8 => Float32, 9 => Float32];
const CORNERS: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Snorm16x2, 2 => Uint32, 3 => Uint32];
const LETTERS: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint16x4, 3 => Uint32, 4 => Float32];
const PLACES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32x2];
const TILES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint32, 2 => Unorm16x4];

type Buffer = Option<wgpu::VertexBufferLayout<'static>>;

const fn buffer<T>(step_mode: wgpu::VertexStepMode, attributes: &'static [wgpu::VertexAttribute]) -> Buffer {
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<T>() as u64,
        step_mode,
        attributes,
    })
}

const PRIM: &[Buffer] = &[buffer::<Prim>(Each, PRIMS)];
const INK: &[Buffer] = &[buffer::<Ink>(Each, INKS)];
const CORNER: &[Buffer] = &[buffer::<Vertex>(Every, CORNERS)];
const LETTER: &[Buffer] = &[buffer::<Letter>(Each, LETTERS)];
const PLACE: &[Buffer] = &[buffer::<[Local; 2]>(Each, PLACES)];
const TILE: &[Buffer] = &[buffer::<Tile>(Each, TILES)];

/// What one pipeline is made of.
struct Recipe<'a> {
    vertex: &'a str,
    fragment: &'a str,
    buffers: &'static [Buffer],
    /// The group after the first.
    group: Option<&'a wgpu::BindGroupLayout>,
    target: (wgpu::TextureFormat, wgpu::BlendState),
}

impl Pipelines {
    /// `format` is that of the textures the picture goes to in the end.
    pub(super) fn new(device: &wgpu::Device, layouts: &Layouts, format: wgpu::TextureFormat) -> Self {
        let source = wgpu::ShaderSource::Wgsl(SHADER.into());
        let module = &device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source });
        let most = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let mask = (
            MASK,
            wgpu::BlendState {
                color: most,
                alpha: most,
            },
        );
        let screen = (format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let recipe = |[vertex, fragment]: [_; 2], buffers, group, target| Recipe {
            vertex,
            fragment,
            buffers,
            group,
            target,
        };
        let composite = Some(&layouts.composite);
        let outlines = Some(&layouts.outlines);
        let recipes = [
            recipe(["mask_vertex", "mask_fragment"], PRIM, None, mask),
            recipe(["area_vertex", "area_fragment"], CORNER, None, mask),
            recipe(["lit_vertex", "lit_fragment"], PRIM, None, mask),
            recipe(["lit_area_vertex", "lit_area_fragment"], CORNER, None, mask),
            recipe(["tint_vertex", "tint_fragment"], PRIM, None, mask),
            recipe(["tint_area_vertex", "tint_area_fragment"], CORNER, None, mask),
            recipe(["lit_tint_vertex", "lit_tint_fragment"], PRIM, None, mask),
            recipe(["lit_tint_area_vertex", "lit_tint_area_fragment"], CORNER, None, mask),
            recipe(["glow_vertex", "lit_fragment"], PRIM, None, mask),
            recipe(["ink_vertex", "ink_fragment"], INK, None, screen),
            recipe(
                ["letter_vertex", "letter_fragment"],
                LETTER,
                Some(&layouts.letters),
                screen,
            ),
            recipe(["page_vertex", "page_fragment"], INK, outlines, screen),
            recipe(["page_area_vertex", "page_area_fragment"], CORNER, outlines, screen),
            recipe(
                ["picture_vertex", "picture_fragment"],
                PLACE,
                Some(&layouts.letters),
                screen,
            ),
            recipe(["sheet_vertex", "sheet_fragment"], &[], composite, screen),
            recipe(["shade_vertex", "shade_fragment"], PRIM, None, mask),
            recipe(["shade_area_vertex", "shade_area_fragment"], CORNER, None, mask),
            recipe(["sheet_vertex", "shading_fragment"], &[], composite, screen),
            recipe(["trace_vertex", "trace_fragment"], PRIM, None, mask),
            recipe(["shade_area_vertex", "trace_area_fragment"], CORNER, None, mask),
            recipe(["sheet_vertex", "tracing_fragment"], &[], composite, screen),
            recipe(["paint_vertex", "paint_fragment"], TILE, composite, screen),
        ];
        let [
            mask,
            area,
            lit,
            lit_area,
            tint,
            tint_area,
            lit_tint,
            lit_tint_area,
            glow,
            ink,
            letter,
            page,
            page_area,
            picture,
            composite,
            shade,
            shade_area,
            shading,
            trace,
            trace_area,
            tracing,
            paint,
        ] = together(recipes, |recipe| make(device, module, layouts, recipe));
        let solids = |prims, areas| Solids { prims, areas };
        Self {
            plain: solids(mask, area),
            lit: solids(lit, lit_area),
            tint: solids(tint, tint_area),
            lit_tint: solids(lit_tint, lit_tint_area),
            glow,
            ink,
            letter,
            page,
            page_area,
            picture,
            composite,
            shade: solids(shade, shade_area),
            shading,
            trace: solids(trace, trace_area),
            tracing,
            paint,
        }
    }
}

fn make(device: &wgpu::Device, module: &wgpu::ShaderModule, layouts: &Layouts, recipe: Recipe) -> wgpu::RenderPipeline {
    let mut groups = vec![Some(&layouts.globals)];
    groups.extend(recipe.group.map(Some));
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &groups,
        immediate_size: 0,
    });
    let (format, blend) = recipe.target;
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(recipe.vertex),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(recipe.vertex),
            compilation_options: Default::default(),
            buffers: recipe.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: if recipe.vertex.ends_with("area_vertex") {
                wgpu::PrimitiveTopology::TriangleList
            } else {
                wgpu::PrimitiveTopology::TriangleStrip
            },
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(recipe.fragment),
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
}
