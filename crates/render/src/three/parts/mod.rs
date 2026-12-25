//! Finds, reads and places the 3D models of parts.
//!
//! - `library`: turns a path as written in a footprint into a file
//! - `read`: reads a model, or what the cache kept of it
//! - `triangles`: a footprint's models as plain triangles, for checks
//! - `loading`: brings all models of a scene to the graphics card, on threads of its own
//!
//! How a model is placed follows KiCad's pcbnew/exporters/step/step_pcb_model.cpp:
//! Copyright (C) 2022 Mark Roszko, 2016 Cirilo Bernardo, 2016-2024 KiCad Developers. GPL-3.0-or-later.

mod library;
mod loading;
mod read;
#[cfg(test)]
mod tests;
mod triangles;

use ecad_model::*;
use glam::{DAffine3, DMat3, DVec3};

pub use library::Library;
pub use loading::{Failed, Progress};
pub(super) use loading::{GpuShape, Shapes};
pub use triangles::triangles;

/// One 3D model of a part, where it stands on the board.
#[derive(Clone, Debug)]
pub struct Placed {
    /// A place in the board's footprints.
    pub part: u32,
    /// A place in the scene's list of models.
    pub model: u32,
    /// From the model's own millimetres to those of the scene: from its origin, y down, z up from the middle.
    pub to: DAffine3,
    pub opacity: f32,
}

/// Where a model stands. `lands` are the heights of what it can stand on, above and below, in millimetres.
pub fn place(part: &Footprint, model: &Model3d, origin: Point, lands: [f64; 2]) -> DAffine3 {
    let turn = |angle: f64, axis: fn(f64) -> DMat3| DAffine3::from_mat3(axis(angle.to_radians()));
    let d = part.place.at - origin;
    // KiCad turns with y pointing up, and here it points down.
    let flip = DAffine3::from_scale(DVec3::new(1.0, -1.0, 1.0));
    let below = part.side == Side::Bottom;
    let stand = if below {
        turn(180.0, DMat3::from_rotation_x)
    } else {
        DAffine3::IDENTITY
    };
    let z = lands[below as usize];
    let [rx, ry, rz] = model.rotate;
    DAffine3::from_translation(DVec3::new(to_mm(d.x), to_mm(d.y), z))
        * flip
        * turn(part.place.angle, DMat3::from_rotation_z)
        * stand
        * DAffine3::from_translation(model.offset.into())
        * turn(-rz, DMat3::from_rotation_z)
        * turn(-ry, DMat3::from_rotation_y)
        * turn(-rx, DMat3::from_rotation_x)
        * DAffine3::from_scale(model.scale.into())
}
