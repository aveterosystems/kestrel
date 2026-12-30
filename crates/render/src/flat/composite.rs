//! How one pass puts layers together, over the ground and its grid.

use bytemuck::{Pod, Zeroable};
use ecad_model::*;

use crate::{
    camera::{Camera, Grid},
    colour::Colour,
};

/// Layers put together in one pass: four mask pictures of four channels.
pub(crate) const BATCH: usize = 16;
/// How many of them may have copper in the colours of its nets.
pub(crate) const TINTS: usize = 4;
/// Stands for a picture of coloured copper that is not there.
const NO_LAYER: u32 = u32::MAX;

/// As `Sheet` in `layers.wgsl`, which says what each is for.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct Composite {
    pub under: Colour,
    pub grid_colour: Colour,
    pub grid: [f32; 4],
    pub grid_at: [f32; 4],
    pub board: Colour,
    pub counts: [u32; 4],
    pub behind: Colour,
    pub hides: [[f32; 4]; BATCH / 4],
    pub colours: [Colour; BATCH],
    pub tints: [u32; TINTS],
    pub kept: [f32; 4],
}

impl Composite {
    /// Lays some colours over what is there, after hiding it by the strength of `under`.
    pub(crate) fn over(under: Colour, colours: &[Colour]) -> Self {
        let mut out = Self {
            under,
            counts: [colours.len() as u32, 0, 0, 0],
            hides: [[1.0; 4]; BATCH / 4],
            tints: [NO_LAYER; TINTS],
            ..Default::default()
        };
        out.colours[..colours.len()].copy_from_slice(colours);
        out
    }

    /// Says which of the layers have coloured copper, in the order of its pictures, how much is left of its colours
    /// where the rest steps back, and how grey they are.
    pub(crate) fn set_tints(&mut self, layers: &[usize], kept: f32, grey: f32) {
        for (to, &layer) in self.tints.iter_mut().zip(layers) {
            *to = layer as u32;
        }
        self.counts[2] = layers.len() as u32;
        (self.kept[0], self.kept[1]) = (kept, grey);
    }

    /// Makes some of the layers hide more of what is below them than their strength says. Where they are not at full
    /// strength they are mixed with `behind` instead.
    pub(crate) fn set_hides(&mut self, behind: Colour, hides: impl Iterator<Item = f32>) {
        self.behind = behind;
        for colour in &mut self.colours {
            for (own, behind) in colour.iter_mut().zip(&behind[..3]) {
                *own -= behind;
            }
        }
        for (to, by) in self.hides.as_flattened_mut().iter_mut().zip(hides) {
            *to = by;
        }
    }

    pub(crate) fn set_grid(&mut self, grid: Option<Grid>, camera: &Camera, ratio: f32, colour: Colour) {
        if let Some(grid) = grid.filter(|grid| grid.step > 0) {
            let (scale, ratio) = (camera.scale, ratio as f64);
            // Tens of steps stand in for single ones once those are too close to tell apart.
            let mut step = grid.step as f64;
            while step * scale < 6.0 * ratio {
                step *= 10.0;
            }
            let near = |step: f64| {
                let off = |origin: Nm, centre: f64| (((origin as f64 - centre).rem_euclid(step)) * scale) as f32;
                [
                    off(grid.origin.x, camera.centre[0]),
                    off(grid.origin.y, camera.centre[1]),
                ]
            };
            let (fine, clear) = (near(step), near(step * 10.0));
            let t = ((step * scale / ratio - 6.0) / 8.0).clamp(0.0, 1.0);
            self.grid = [
                (step * scale) as f32,
                (step * 10.0 * scale) as f32,
                (t * t * (3.0 - 2.0 * t)) as f32,
                0.0,
            ];
            self.grid_at = [fine[0], fine[1], clear[0], clear[1]];
            self.grid_colour = colour;
            self.counts[1] = grid.lines as u32;
        }
    }
}
