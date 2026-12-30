//! A board seen from straight above: what is on it, how it is drawn, and what can be picked.
//!
//! - `scene`: the board as lists the graphics card can draw
//! - `items`, `index` and `layers`: the things on it, where they are, and what kind of layer they are on
//! - `view` and `theme`: how it is looked at, and its colours
//! - `labels`: names of nets, pads and parts
//! - `light`: how light travels along a net
//! - `paint`: results over the copper
//! - `ratsnest`: the connections still to route
//! - `laying`: copper that is being laid
//! - `shading`: the room that things ask a track to leave
//! - `pick`: what is under a point or in a box
//! - `patch`: what has changed since a scene was made
//! - `render`: the drawing itself

mod fault;
mod index;
pub(crate) mod items;
mod labels;
pub(crate) mod layers;
mod laying;
mod light;
pub(crate) mod paint;
mod patch;
mod pick;
mod ratsnest;
pub(crate) mod render;
pub(crate) mod scene;
mod shading;
mod theme;
mod view;

pub use fault::Fault;
pub use items::Item;
pub use laying::Laying;
pub use light::Light;
pub use paint::{Painting, RAMP, Square, Through};
pub use patch::{GpuPatch, Patch};
pub use ratsnest::{Pulled, Ratsnest};
pub use render::{GpuScene, Renderer};
pub use scene::Scene;
pub use shading::{Shade, Shading};
pub use theme::{DARK_COPPER, LIGHT_COPPER, Theme, copper_colour};
pub use view::{LayerMode, Rest, Strengths, UNDER_WAY, View};
