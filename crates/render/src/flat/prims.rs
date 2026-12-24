//! Solids as the graphics card takes them.

use bytemuck::{Pod, Zeroable};
use ecad_model::*;

use crate::{
    geometry::Solid,
    mesh::{self, Local, local},
};

/// The kinds of thing that have a strength of their own.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
pub(crate) enum Class {
    Track,
    Pad,
    Via,
    Area,
    Graphic,
    Outline,
    /// An opening in the mask, which shows as its edge.
    Opening,
    /// Drawings of a part that is not placed, and the cross over it.
    Unplaced,
}

/// The kinds of solid, as in the shader.
pub(crate) const LINE: u32 = 0;
pub(crate) const ARC: u32 = 1;
pub(crate) const BOX: u32 = 2;
pub(crate) const EDGE: u32 = 3;

/// Set for a letter with an outline, whatever kind it says it is.
pub(crate) const LETTER: u32 = 1 << 7;

/// A solid as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct Prim {
    /// Start of a line or edge, middle of the rest.
    pub a: Local,
    /// End of a line or edge, half the size of a box, or an arc's radius and middle angle.
    pub b: Local,
    /// Half the width, or the corner radius of a box.
    pub r: f32,
    /// A box's angle, half an arc's angle, or for a line the size of what it is part of:
    /// it fades away once that is too small to read. Zero never fades.
    pub e: f32,
    /// Kind, class, sharp ends and layer.
    pub bits: u32,
    /// Copper layers this is on, for things on several. In lit copper, how far the light travels to each end.
    pub mask: u32,
}

/// A solid in one colour, straight onto the picture. For marks, holes and outlines.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct Ink {
    pub prim: Prim,
    /// A place in the shader's palette.
    pub colour: u32,
    /// Pixels to add on every side.
    pub grow: f32,
    /// Pixels wide when only the outline is wanted. Zero fills it.
    pub line: f32,
    /// Pixels in a dash and the gap after it. Zero is solid.
    pub dash: f32,
}

/// The numbers a prim packs together.
pub(crate) fn bits(kind: u32, class: Class, layer: usize) -> u32 {
    kind | (class as u32) << 2 | (layer as u32) << 8
}

impl Prim {
    /// Its place among the layers.
    pub(crate) fn layer(&self) -> usize {
        (self.bits >> 8 & 0xff) as usize
    }

    /// Every solid but a polygon, which has to be a mesh.
    pub(crate) fn new(solid: &Solid, class: Class, layer: usize, origin: Point) -> Option<Self> {
        let prim = |kind, a, b, r: f64, e: f64| Self {
            a,
            b,
            r: r as f32,
            e: e as f32,
            bits: bits(kind, class, layer),
            mask: u32::MAX,
        };
        Some(match solid {
            Solid::Line { a, b, r } => prim(LINE, local(*a, origin), local(*b, origin), *r, 0.0),
            Solid::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let mid = (*mid as f32).to_bits() as i32;
                prim(ARC, local(*c, origin), [radius.round() as i32, mid], *r, *half)
            }
            Solid::Box { c, half, r, angle } => {
                let half = [half.0.min(1e9) as i32, half.1.min(1e9) as i32];
                prim(BOX, local(*c, origin), half, *r, angle.to_radians())
            }
            Solid::Poly(_) => return None,
        })
    }

    /// The soft edge of a mesh.
    pub(crate) fn edge(e: &mesh::Edge, class: Class, layer: usize) -> Self {
        Self {
            a: e.a,
            b: e.b,
            bits: bits(EDGE, class, layer) | (e.sharp[0] as u32) << 5 | (e.sharp[1] as u32) << 6,
            mask: u32::MAX,
            ..Default::default()
        }
    }

    /// The smallest upright box around it.
    pub(crate) fn reach(&self) -> [Local; 2] {
        let r = self.r.ceil() as i32;
        let r = match self.bits & 3 {
            BOX => (self.b[0] as f64).hypot(self.b[1] as f64).ceil() as i32,
            ARC => self.b[0].saturating_add(r),
            _ => {
                let lo = [self.a[0].min(self.b[0]) - r, self.a[1].min(self.b[1]) - r];
                return [lo, [self.a[0].max(self.b[0]) + r, self.a[1].max(self.b[1]) + r]];
            }
        };
        [self.a.map(|v| v.saturating_sub(r)), self.a.map(|v| v.saturating_add(r))]
    }
}

/// A painted square, with a value at each corner.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Tile {
    pub min: [i32; 2],
    pub side: i32,
    pub values: [u16; 4],
}
