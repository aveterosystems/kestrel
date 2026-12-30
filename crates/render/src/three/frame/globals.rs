//! The numbers every program reads for one frame.

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use glam::DVec3;

use super::{COPPERS, sight::Sight};
use crate::{
    board::{LayerMode, RAMP},
    colour::{Colour, rgb},
    three::{
        cut::Saw,
        scene::Scene,
        stack::{Finish, Sheet, Stack},
        view::View,
    },
};

const SLABS: usize = 80;
/// Copper this far apart is pulled apart for good, and everything but copper has turned to glass.
const APART: f64 = 0.8;
/// Raw copper and laminate.
const COPPER: [f32; 4] = [0.93, 0.55, 0.38, 0.30];
const LAMINATE: Colour = rgb(0xb9ac82);

/// As in `space.wgsl`, which says what each is for.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub x: [f32; 4],
    pub y: [f32; 4],
    pub z: [f32; 4],
    pub w: [f32; 4],
    pub centre: [i32; 2],
    pub part: [f32; 2],
    pub half: [f32; 2],
    pub height: f32,
    pub ratio: f32,
    pub eye: [f32; 4],
    pub cut: [f32; 4],
    pub map: [f32; 4],
    pub more: [f32; 4],
    pub field: [f32; 4],
    pub faces: [f32; 4],
    pub lift: [f32; 4],
    pub ground: [f32; 4],
    pub paints: [[f32; 4]; 10],
    pub slabs: [[f32; 4]; SLABS],
    pub counts: [f32; 4],
    pub layers: [[f32; 4]; COPPERS],
    pub levels: [[f32; 4]; COPPERS],
    pub rows: [f32; 4],
    pub paint: [f32; 4],
    pub board: [f32; 4],
    pub ramp: [Colour; 5],
}

impl Globals {
    /// What the scene and the view decide. Shadows, light and results come later, as they settle.
    pub fn new(
        scene: &Scene,
        view: &View,
        sight: &Sight,
        moved: &[f64],
        saw: Option<Saw>,
        share: u32,
        tall: [f64; 2],
    ) -> Self {
        let stack = &scene.stack;
        let [first, last] = [moved[0], moved[moved.len() - 1]];
        let [top, bottom] = stack.faces();
        let [inner_top, inner_bottom] = stack.laminate();
        let apart = if view.mode == LayerMode::Only {
            1.0
        } else {
            (view.spread.max(0.0) / MM as f64 / APART).min(1.0)
        };
        let coppers = stack.copper.len().min(COPPERS);
        let slabs = slabs(stack, moved);
        let (layers, levels) = coppers_of(stack, view, moved);
        let (low, high) = space(scene, [tall[0] + last, tall[1] + first]);
        Self {
            ratio: view.pixel_ratio / share as f32,
            cut: saw.map_or([0.0; 4], |s| cut(&s, sight.centre)),
            more: [1.0, 0.0, 0.0, 0.0],
            faces: [top + first, bottom + last, inner_top + first, inner_bottom + last].map(|v| v as f32),
            lift: [first as f32, last as f32, 0.0, 0.0],
            ground: linear(view.theme.ground),
            paints: paints(stack, view),
            slabs,
            counts: [
                stack.slabs.len().min(SLABS) as f32,
                coppers as f32,
                apart as f32,
                masked(scene, view) as u8 as f32,
            ],
            layers,
            levels,
            board: view.theme.board,
            ramp: view.painting.as_ref().map_or(RAMP, |p| p.ramp),
            ..sight.globals(low, high)
        }
    }
}

/// The box everything is in, with some room around it.
fn space(scene: &Scene, [low, high]: [f64; 2]) -> (DVec3, DVec3) {
    let (r, o) = (scene.flat.bounds, scene.flat.origin);
    let place = |x: Nm, o: Nm| (x - o) as f64 / MM as f64;
    (
        DVec3::new(place(r.min.x, o.x) - 5.0, place(r.min.y, o.y) - 5.0, low - 0.5),
        DVec3::new(place(r.max.x, o.x) + 5.0, place(r.max.y, o.y) + 5.0, high + 0.5),
    )
}

fn cut(saw: &Saw, centre: DVec3) -> [f32; 4] {
    let mut out = [0.0; 4];
    out[saw.across()] = saw.side as f32;
    out[3] = (saw.side * (saw.at - centre[saw.across()])) as f32;
    out
}

/// Whether mask shows on any side.
fn masked(scene: &Scene, view: &View) -> bool {
    let layers = scene.flat.board.layers.iter().enumerate().take(128);
    let mut masks = layers.filter(|(_, l)| l.kind == LayerKind::Mask);
    masks.any(|(i, _)| view.visible.contains(LayerId(i as u8)))
}

/// Each slab with its top, bottom, kind and which copper it is or lies below.
fn slabs(stack: &Stack, moved: &[f64]) -> [[f32; 4]; SLABS] {
    let mut out = [[0.0; 4]; SLABS];
    let mut below = 0;
    for (to, s) in out.iter_mut().zip(&stack.slabs) {
        if let Sheet::Copper(i) = s.sheet {
            below = i;
        }
        let kind = match s.sheet {
            Sheet::Mask => 0.0,
            Sheet::Copper(_) => 1.0,
            Sheet::Core => 2.0,
            Sheet::Prepreg => 3.0,
        };
        let by = moved.get(below).copied().unwrap_or(0.0);
        *to = [(s.top + by) as f32, (s.bottom + by) as f32, kind, below as f32];
    }
    out
}

/// The colour of each copper layer as in 2D, and its top and bottom.
fn coppers_of(stack: &Stack, view: &View, moved: &[f64]) -> ([[f32; 4]; COPPERS], [[f32; 4]; COPPERS]) {
    let theme = &view.theme;
    let colour = |l: LayerId| linear(theme.layers.get(l.0 as usize).copied().unwrap_or(theme.faint));
    let mut layers = [[0.0; 4]; COPPERS];
    let mut levels = [[0.0; 4]; COPPERS];
    for (i, l) in stack.copper.iter().take(COPPERS).enumerate() {
        let [top, bottom] = stack.copper_at(i);
        layers[i] = colour(*l);
        levels[i] = [(top + moved[i]) as f32, (bottom + moved[i]) as f32, 0.0, 0.0];
    }
    if view.mode == LayerMode::Only {
        layers[0] = colour(view.active);
    }
    (layers, levels)
}

/// What the board is made of and what is picked out on it, in the order of the names in `shading.wgsl`.
fn paints(stack: &Stack, view: &View) -> [[f32; 4]; 10] {
    let theme = &view.theme;
    let mask = |i: usize| linear(view.mask.unwrap_or(stack.mask[i]));
    let silk = |i: usize| printed(linear(stack.silk[i]), mask(i));
    let finish = match stack.finish {
        Finish::Gold => [0.95, 0.60, 0.12, 0.26],
        Finish::Tin => [0.58, 0.585, 0.59, 0.38],
        Finish::Silver => [0.74, 0.73, 0.70, 0.30],
        Finish::Copper => COPPER,
    };
    [
        mask(0),
        mask(1),
        silk(0),
        silk(1),
        finish,
        COPPER,
        linear(LAMINATE),
        linear(theme.gold),
        linear(theme.action),
        linear(theme.ink),
    ]
}

/// The colour of the printing. White on a white mask could not be read, so makers print those boards in black.
fn printed(silk: [f32; 4], mask: [f32; 4]) -> [f32; 4] {
    let is_pale = |c: [f32; 4]| c[0] * 0.25 + c[1] * 0.6 + c[2] * 0.15 > 0.4;
    if is_pale(silk) && is_pale(mask) {
        linear(rgb(0x1a1d1f))
    } else {
        silk
    }
}

/// Light is added up, so colours have to be as strong as they look.
fn linear([r, g, b, a]: Colour) -> [f32; 4] {
    let one = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [one(r), one(g), one(b), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_white_mask_is_printed_in_black() {
        let [white, black, green] = [0xdfe3e2, 0x1a1d1f, 0x0b5a33].map(|c| linear(rgb(c)));
        assert_eq!(printed(white, white), black);
        assert_eq!(printed(white, green), white);
        assert_eq!(printed(black, white), black);
        assert_eq!(printed(black, green), black);
    }
}
