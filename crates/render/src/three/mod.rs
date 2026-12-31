//! The board in 3D, held the same way as the 2D canvas.
//!
//! - `stack`: how high every layer lies and what colour it is
//! - `scene`: the body of the board and its holes
//! - `shape`: 3D models as lists for the graphics card
//! - `parts`: finds, reads and loads the models, and puts them on the board
//! - `generic`: Kestrel's own models, built from a package's sizes, for parts whose model is missing
//! - `camera` and `view`: where the board is seen from, and what is shown of it
//! - `cut`: which side of a cut stays
//! - `veil`: what stands in the air round the board: a field, and which way something radiates
//! - `frame`: works out what one picture needs
//! - `render`: draws it, with the programs in `shaders`
//! - `pick`: what lies under the pointer
//! - `truth`: compares models with what KiCad exports, for tests

mod camera;
mod cut;
mod frame;
mod generic;
mod parts;
mod pick;
mod render;
mod scene;
mod shape;
mod stack;
#[cfg(test)]
mod truth;
mod veil;
mod view;

pub use camera::{Camera, Face, LENS, Volume};
pub use generic::{Family, Fit, Generic, Height, Sizes, Source, generic, pads, solid};
pub use parts::{Failed, Library, Progress, place, triangles};
pub use pick::Hit;
#[cfg(test)]
pub(crate) use render::SHADER;
pub use render::{GpuScene, Renderer};
pub use scene::Scene;
pub use stack::{COVERS, Finish, Sheet, Slab, Stack, cover_colour};
pub use veil::{Doughnut, Sheet as FieldSheet, Veils};
pub use view::{Axis, Cut, Quality, View};
