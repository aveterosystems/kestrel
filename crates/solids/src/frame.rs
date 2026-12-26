//! From the board to the file: millimetres from the chosen origin, y up, and z from the bottom of the laminate, as
//! KiCad's STEP files have it.

use ecad_model::{Point, to_mm};
use ecad_render::three::Stack;
use glam::{DAffine3, DVec3};

/// Where the file's 0, 0, 0 is on the board.
pub(crate) struct Frame {
    pub origin: Point,
    /// The height of the bottom of the laminate, as the 3D view measures it.
    pub bottom: f64,
}

impl Frame {
    pub fn new(origin: Point, stack: &Stack) -> Self {
        Self {
            origin,
            bottom: stack.laminate()[1],
        }
    }

    /// A place on the board in the file's millimetres.
    pub fn point(&self, p: Point) -> [f64; 2] {
        [to_mm(p.x - self.origin.x), -to_mm(p.y - self.origin.y)]
    }

    /// A height of the 3D view in the file.
    pub fn z(&self, z: f64) -> f64 {
        z - self.bottom
    }

    /// Where the 3D view puts a model, from the origin and y down, in the file.
    pub fn model(&self, to: DAffine3) -> DAffine3 {
        DAffine3::from_translation(DVec3::new(0.0, 0.0, -self.bottom))
            * DAffine3::from_scale(DVec3::new(1.0, -1.0, 1.0))
            * to
    }
}
