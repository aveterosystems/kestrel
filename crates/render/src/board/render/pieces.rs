//! What has changed since the scene was made: small scenes, each drawn with globals of its own.

use ecad_model::*;

use super::{names::Names, upload::GpuScene};
use crate::{board::View, flat::Flat};

/// A small scene, and how far it is from its place.
pub(super) struct Piece<'a> {
    pub gpu: &'a GpuScene,
    pub moved: Point,
}

impl Piece<'_> {
    /// What its places count from, once moved.
    pub fn origin(&self) -> Point {
        self.gpu.scene.origin + self.moved
    }
}

/// The pieces of a view's patch: those in their places, then those that move with the view.
pub(super) fn pieces(view: &View) -> impl Iterator<Item = Piece<'_>> {
    let both = view
        .patch
        .iter()
        .flat_map(|p| p.pieces.iter().zip([Point::ZERO, view.moved]));
    both.filter_map(|(gpu, moved)| {
        Some(Piece {
            gpu: gpu.as_ref()?,
            moved,
        })
    })
}

/// What the renderer keeps for one piece.
pub(super) struct Room {
    pub globals: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
    pub names: Names,
}

impl Room {
    pub fn new(device: &wgpu::Device, flat: &Flat) -> Self {
        let (globals, bind) = flat.own_globals(device);
        Self {
            globals,
            bind,
            names: Names::new(device),
        }
    }
}
