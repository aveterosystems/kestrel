//! Draws boards and schematic sheets into any texture with wgpu. It knows nothing about windows or interfaces.
//!
//! [`Scene::build`] does the slow work and belongs on a background thread, as does [`GpuScene::new`].
//! After that a [`Renderer`] draws a [`View`] of it, and nothing in a view needs either again.
//! For a sheet it is the same with [`SheetScene`], [`GpuSheet`], [`SheetRenderer`] and [`SheetView`],
//! and for a board in 3D with the types of [`three`]. [`SheetPrint`] is the same drawing of a sheet as plain lines,
//! areas and texts, for a PDF.

// What is drawn.
mod board;
mod schematic;
pub mod three;

// How it is looked at.
mod camera;
mod colour;
mod settle;

// What they are drawn with.
mod flat;
mod geometry;
mod gpu;
mod mesh;
mod serial;

#[cfg(test)]
mod direct3d;

pub use board::{
    Fault, GpuPatch, GpuScene, Item, LayerMode, Laying, Light, Painting, Patch, Pulled, RAMP, Ratsnest, Ready,
    Renderer, Rest, Scene, Shade, Shading, Square, Strengths, Theme, Through, UNDER_WAY, View, copper_colour,
};
pub use camera::{Camera, Grid};
pub use colour::{Colour, contrast, rgb};
pub use flat::{
    dimension::gap_side,
    flags::Flags,
    marks::{Mark, Tone},
    net_colours::{NetColours, NetStyle},
};
pub use geometry::Solid;
pub use gpu::TooLarge;
pub use schematic::{
    GpuSheet, Lettering, NetSigns, PairRule, PairRules, Placed, Plotted, Printed, PrintedText, SheetFault, SheetLight,
    SheetPrint, SheetRenderer, SheetScene, SheetStyle, SheetTheme, SheetView, SymbolStyle,
};
