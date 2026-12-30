//! Net names, pad numbers and part names, laid out each frame for what is in view.
//!
//! Letters come from the stroke font, kept as a small picture of distances so that they stay
//! sharp at any size and can have a halo.
//!
//! - `letters`: that picture, and words made from it
//! - `build`: finds what can be named, once for each board
//! - `parts`, `tracks`, `pads` and `vias`: write those names in one frame
//! - `writer`: sets a word where there is room for it

mod build;
mod letters;
mod pads;
mod parts;
#[cfg(test)]
mod tests;
mod tracks;
mod vias;
mod writer;

use std::sync::Arc;

use ecad_model::*;

use super::{
    Scene, View,
    scene::{Hidden, Owner},
};
use crate::{
    flat::{Letter, prims::Ink},
    mesh::Local,
};
use letters::Word;
use writer::Writer;

struct TrackName {
    of: Owner,
    a: Local,
    b: Local,
    width: f32,
    net: u32,
    /// The parts of the track no pad or via covers, from 0 to 1.
    free: Vec<(f32, f32)>,
}

struct PadName {
    of: Owner,
    at: Local,
    /// Width and height as they lie on the board.
    size: [f32; 2],
    hole: f32,
    /// Vias lie on it, so its letters are partly on copper and partly on rings.
    has_vias: bool,
    layers: LayerSet,
    number: u32,
    net: u32,
}

struct ViaName {
    of: Owner,
    at: Local,
    /// Half its width.
    radius: f32,
    layers: LayerSet,
    /// The first and the last layer it joins, as numbers.
    span: u32,
    net: u32,
}

struct PartName {
    of: Owner,
    uuid: Arc<str>,
    min: Local,
    max: Local,
    side: Side,
    word: u32,
    pads: usize,
    /// Where its name is printed on the board, and how high.
    printed: Option<(LayerId, f32)>,
}

/// Every name on a board, and the letters to write them with.
pub(crate) struct Labels {
    pub picture: Vec<u8>,
    pub size: [u32; 2],
    words: Vec<Word>,
    /// By layer, widest first.
    tracks: Vec<Vec<TrackName>>,
    /// Largest first.
    pads: Vec<PadName>,
    /// Largest first.
    vias: Vec<ViaName>,
    parts: Vec<PartName>,
    /// What stands between the number of a pad and its net on one line.
    colon: u32,
    origin: Point,
}

impl Labels {
    /// Letters for this picture, and the bars over them. `moved` is how far everything named has moved, and
    /// what is hidden has no name.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn frame(
        &self,
        scene: &Scene,
        view: &View,
        size: [u32; 2],
        moved: Point,
        hidden: Option<&Hidden>,
        letters: &mut Vec<Letter>,
        bars: &mut Vec<Ink>,
    ) {
        let mut writer = Writer::new(view, size, self.origin + moved, letters, bars);
        let shown = |of: Owner| hidden.is_none_or(|h| !h.owners.contains(&of));
        // The larger names go first, and nothing is written over another.
        self.write_parts(scene, view, &shown, &mut writer);
        self.write_tracks(scene, view, &shown, &mut writer);
        self.write_pads(scene, view, &shown, &mut writer);
        self.write_vias(scene, view, &shown, &mut writer);
    }
}
