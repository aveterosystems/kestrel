//! The board in 3D, held the same way as the 2D canvas.

mod camera;
mod cut;
mod frame;
mod parts;
mod pick;
mod pipelines;
mod render;
mod scene;
mod shape;
mod stack;
#[cfg(test)]
mod truth;
mod view;

pub use camera::{Camera, Face, LENS, Volume};
pub use parts::{Failed, Library, Progress};
pub use pick::Hit;
#[cfg(test)]
pub(crate) use pipelines::SHADER;
pub use render::{GpuScene, Renderer};
pub use scene::Scene;
pub use stack::{Finish, Sheet, Slab, Stack};
pub use view::{Axis, Cut, Quality, View};
