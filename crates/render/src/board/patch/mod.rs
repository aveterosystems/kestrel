//! What has changed on a board since its scene was made, so that it shows at once.
//!
//! Making a scene of a large board takes longer than a frame. Until there is a new one the old one is drawn
//! without what changed, and small scenes of what is there now go in between its layers. One of them can move
//! with the pointer at no cost at all.
//!
//! - `chosen`: a board of some items alone, and their numbers on the whole board
//! - `pick`: what is under a point or in a box while there is a patch
//!
//! [`Patch::new`] and [`GpuPatch::new`] belong on a background thread, as those of a scene do.

mod chosen;
mod pick;

use std::sync::Arc;

use ecad_model::*;

use super::{GpuScene, Item, Scene, scene::Hidden};
use crate::gpu::TooLarge;
use chosen::Chosen;

/// What to draw in place of parts of a scene.
pub struct Patch {
    /// The board as it is now. What is selected or picked goes by its numbers.
    pub board: Board,
    pub(crate) hidden: Hidden,
    /// Those that are where they belong, and those that move with the view.
    pieces: [Option<Piece>; 2],
}

/// Some items in a scene of their own.
struct Piece {
    scene: Arc<Scene>,
    chosen: Chosen,
}

impl Patch {
    /// `gone` has the scene's own numbers, and is what it shows no longer. `fresh` and `moving` have those of
    /// `board`, and are drawn from there.
    pub fn new(scene: &Scene, board: &Board, gone: &[Item], fresh: &[Item], moving: &[Item]) -> Self {
        let piece = |items: &[Item]| {
            let chosen = Chosen::new(board, items);
            (!items.is_empty()).then(|| Piece {
                scene: Arc::new(Scene::of_some(&chosen.board)),
                chosen,
            })
        };
        Self {
            board: board.clone(),
            hidden: scene.owners.hide(gone.iter().copied()),
            pieces: [piece(fresh), piece(moving)],
        }
    }
}

/// A patch copied to the graphics card.
pub struct GpuPatch {
    /// What it was copied from.
    pub patch: Arc<Patch>,
    pub(crate) pieces: [Option<GpuScene>; 2],
}

impl GpuPatch {
    /// Can run on a background thread.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, patch: Arc<Patch>) -> Result<Self, TooLarge> {
        let copy = |piece: &Option<Piece>| {
            let scene = piece.as_ref().map(|p| p.scene.clone());
            scene.map(|s| GpuScene::new(device, queue, s)).transpose()
        };
        let pieces = [copy(&patch.pieces[0])?, copy(&patch.pieces[1])?];
        Ok(Self { patch, pieces })
    }
}

impl std::fmt::Debug for GpuPatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuPatch").finish_non_exhaustive()
    }
}
