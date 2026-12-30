//! The numbers every program reads for one frame.

use bytemuck::{Pod, Zeroable};
use ecad_model::*;

use super::palette::{LAYERS, PALETTE};
use crate::{camera::Camera, colour::Colour};

/// As in `solids.wgsl`, which says what each is for.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Globals {
    pub half: [f32; 2],
    pub flip: f32,
    pub scale: f32,
    pub centre: [i32; 2],
    pub part: [f32; 2],
    pub inset: f32,
    pub ratio: f32,
    pub shown: u32,
    pub active_mask: u32,
    pub others: f32,
    pub front: f32,
    pub field_scale: f32,
    pub halo: f32,
    pub field_from: [f32; 2],
    pub linear: f32,
    pub fade: f32,
    pub classes: [f32; 8],
    pub layers: [[f32; 4]; LAYERS],
    pub palette: [Colour; PALETTE],
    pub paint: [f32; 4],
    pub shade: [f32; 4],
    pub look: [f32; 4],
    pub pattern: [f32; 4],
    pub ramp: [Colour; 5],
}

impl Globals {
    /// What the camera decides. The rest is zero.
    pub(crate) fn seen(camera: &Camera, origin: Point, size: [u32; 2], ratio: f32) -> Self {
        // The camera's place in whole nanometres, and what is left over.
        let from = [origin.x as f64, origin.y as f64];
        let at = [0, 1].map(|i| (camera.centre[i] - from[i]).clamp(-1e9, 1e9));
        Self {
            half: [size[0] as f32 / 2.0, size[1] as f32 / 2.0],
            flip: if camera.flipped { -1.0 } else { 1.0 },
            scale: camera.scale as f32,
            centre: at.map(|v| v.floor() as i32),
            part: at.map(|v| (v - v.floor()) as f32),
            ratio,
            front: 1.0,
            fade: 1.0,
            ..Self::zeroed()
        }
    }
}
