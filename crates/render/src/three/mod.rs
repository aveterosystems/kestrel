//! The board in 3D, held the same way as the 2D canvas.

mod camera;
mod parts;
mod scene;
mod shape;
mod stack;

pub use camera::{Camera, Face, LENS, Volume};
pub use parts::{Failed, Library, Progress};
pub use scene::Scene;
pub use stack::{Finish, Sheet, Slab, Stack};
