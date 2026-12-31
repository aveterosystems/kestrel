//! The programs the 3D view runs on the graphics card, and the shapes of what they read.
//!
//! The system compiles each one the first time it sees it, which takes a tenth of a second or more. It works on
//! several at once, so they are all made side by side.

use std::{panic::resume_unwind, thread};

use wgpu::VertexStepMode::{Instance as Each, Vertex as Every};

use super::{
    layouts::Layouts,
    recipe::{Deep, Kit, LESS, MOST, OVER, Recipe},
    standing::Instance,
};
use crate::{
    flat::prims::{Prim, Tile},
    gpu::{VertexBuffer, together, vertices},
    mesh::Vertex,
    three::{
        frame::Face,
        scene::{Hole, Wall},
        shape::Corner,
        veil,
    },
};

pub(super) const COVER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(super) const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub(super) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub(super) const HEIGHT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
pub(super) const PICKED: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
pub(super) const SAMPLES: u32 = 4;

pub(crate) const SHADER: &str = concat!(
    include_str!("../shaders/space.wgsl"),
    include_str!("../shaders/solids.wgsl"),
    include_str!("../shaders/areas.wgsl"),
    include_str!("../shaders/shading.wgsl"),
    include_str!("../shaders/faces.wgsl"),
    include_str!("../shaders/surface.wgsl"),
    include_str!("../shaders/sheet.wgsl"),
    include_str!("../shaders/sides.wgsl"),
    include_str!("../shaders/parts.wgsl"),
    include_str!("../shaders/heights.wgsl"),
    include_str!("../shaders/results.wgsl"),
    include_str!("../shaders/section.wgsl"),
    include_str!("../shaders/veil.wgsl"),
    include_str!("../shaders/last.wgsl"),
);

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
    /// The field over the board, and the doughnut something radiates in.
    pub veils: [wgpu::RenderPipeline; 2],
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

const VEILS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];

const PRIM: &[VertexBuffer] = &[vertices::<Prim>(Each, PRIMS)];
const AREA: &[VertexBuffer] = &[vertices::<Vertex>(Every, AREAS)];
const HOLE: &[VertexBuffer] = &[vertices::<Hole>(Each, PRIMS)];
const TILE: &[VertexBuffer] = &[vertices::<Tile>(Each, TILES)];
const PLACE: &[VertexBuffer] = &[vertices::<[f32; 2]>(Every, PLACES)];
const FACE: &[VertexBuffer] = &[vertices::<[f32; 2]>(Every, PLACES), vertices::<Face>(Each, FACES)];
const WALL: &[VertexBuffer] = &[vertices::<Wall>(Every, WALLS)];
const VEIL: &[VertexBuffer] = &[vertices::<veil::Corner>(Every, VEILS)];
const PART: &[VertexBuffer] = &[
    vertices::<Corner>(Every, CORNERS),
    vertices::<Instance>(Each, INSTANCES),
];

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
            let solid = scope.spawn(|| together([false, true], |cut| Solid::new(kit, cut)));
            let veils = scope.spawn(|| Self::veils(kit));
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
                veils: veils.join().unwrap_or_else(|panic| resume_unwind(panic)),
                solid: solid.join().unwrap_or_else(|panic| resume_unwind(panic)),
            }
        })
    }

    fn veils(kit: Kit) -> [wgpu::RenderPipeline; 2] {
        let groups = &[&kit.layouts.main];
        kit.together(["field_fragment", "doughnut_fragment"].map(|fragment| Recipe {
            vertex: "veil_vertex",
            fragment,
            buffers: VEIL,
            groups,
            target: Some((PICTURE, OVER)),
            deep: Deep::Read,
            cut: false,
        }))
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
        let painted = &[&kit.layouts.main, &kit.layouts.results];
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
