//! Draws a board into any texture with wgpu. It knows nothing about windows or interfaces.
//!
//! [`Scene::build`] does the slow work and belongs on a background thread, as does [`GpuScene::new`].
//! After that a [`Renderer`] draws a [`View`] of it, and nothing in a view needs either again.

mod geo;
mod labels;
mod light;
mod mesh;
mod pick;
mod render;
mod scene;
mod text;
pub mod three;
mod view;

pub use light::Light;
pub use render::{GpuScene, Renderer, TooLarge};
pub use scene::{Item, Scene};
pub use view::{Camera, Colour, Grid, LayerMode, Mark, Strengths, Theme, Tone, View, rgb};
