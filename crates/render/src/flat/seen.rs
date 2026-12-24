//! The part of a drawing that is in view.

use ecad_model::*;

use crate::{camera::Camera, mesh::Local};

/// Nanometres from the drawing's origin.
pub(crate) struct Seen {
    pub min: [i64; 2],
    pub max: [i64; 2],
    /// Things smaller than this have faded away.
    pub small: f32,
}

impl Seen {
    /// `width` is how much of its width is left while a board turns over, from 0 to 1.
    pub fn new(camera: &Camera, width: f32, ratio: f32, origin: Point, size: [u32; 2]) -> Self {
        // A few pixels more, for soft edges and lines drawn wider than they are.
        let slack = (4.0 * ratio.max(1.0) as f64 / camera.scale) as Nm;
        let mut r = camera.area(size).grown(slack);
        // More fits in sideways while the board turns over.
        let more = ((r.max.x - r.min.x) as f32 / 2.0 * (1.0 / width - 1.0)) as Nm;
        (r.min.x, r.max.x) = (r.min.x - more, r.max.x + more);
        Self {
            min: [r.min.x - origin.x, r.min.y - origin.y],
            max: [r.max.x - origin.x, r.max.y - origin.y],
            small: 1.8 * ratio / camera.scale as f32,
        }
    }

    /// Whether something in this box is worth drawing. A `size` of zero never fades.
    pub fn sees(&self, min: Local, max: Local, size: f32) -> bool {
        let away = (0..2).any(|i| i64::from(max[i]) < self.min[i] || i64::from(min[i]) > self.max[i]);
        !away && (size == 0.0 || size >= self.small)
    }
}
