//! Draws boards and schematic sheets into any texture with wgpu. It knows nothing about windows or interfaces.
//!
//! [`Scene::build`] does the slow work and belongs on a background thread, as does [`GpuScene::new`].
//! After that a [`Renderer`] draws a [`View`] of it, and nothing in a view needs either again.
//! For a sheet it is the same with [`SheetScene`], [`GpuSheet`], [`SheetRenderer`] and [`SheetView`].

mod geometry;
mod labels;
mod light;
mod mesh;
mod paint;
mod pick;
mod render;
mod scene;
mod sheet;
mod text;
pub mod three;
mod view;

pub use light::Light;
pub use paint::{Painting, RAMP, Square, Through};
pub use render::{
    GpuScene, Renderer, TooLarge,
    sheet::{GpuSheet, SheetRenderer},
};
pub use scene::{Item, Scene};
pub use sheet::{SheetLight, SheetScene, SheetTheme, SheetView};
pub use view::{Camera, Colour, Grid, LayerMode, Mark, Strengths, Theme, Tone, View, rgb};
