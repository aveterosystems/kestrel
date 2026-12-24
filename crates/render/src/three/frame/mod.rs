//! What to draw for one view: where everything is on the screen, and what goes into which channel.
//!
//! - `sight`: where the viewer is, and what they see of the board
//! - `globals`: the numbers every program reads
//! - `plan`: things to draw, and the channels they go into
//! - `faces`: the faces of the board, pulled apart or one alone
//! - `outside`: a face of the whole board as it is made
//! - `copper`: copper of one layer, plain, lit or with results
//! - `rows`: what lies along the cut

mod copper;
mod faces;
mod globals;
mod outside;
mod plan;
mod rows;
mod sight;

use ecad_model::*;
use glam::DVec3;

use crate::{
    board::{self, LayerMode},
    flat::seen::Seen,
    three::{
        cut::Saw,
        scene::{Hole, Scene},
        stack::Stack,
        view::View,
    },
};
pub use globals::Globals;
pub use plan::{Cover, Face, Job, Plan, Slot};
pub use rows::Rows;
use sight::Sight;

/// The most layers of copper there is room for in the shader.
const COPPERS: usize = 32;

/// All that is worked out for one picture.
pub struct Frame<'a> {
    pub globals: Globals,
    pub seen: Seen,
    /// How fine flat things are drawn, and those that only shine through.
    pub detail: [usize; 2],
    /// Whether this is the board as it is made, in one piece.
    pub whole: bool,
    pub barrels: bool,
    scene: &'a Scene,
    view: &'a View,
    sight: Sight,
    /// Pixels for each millimetre at the nearest place on the board.
    near: f64,
    moved: Vec<f64>,
    saw: Option<Saw>,
}

/// How far each copper layer is from where it belongs, in millimetres. There is always one.
pub fn moved(stack: &Stack, view: &View) -> Vec<f64> {
    let only = view.mode == LayerMode::Only;
    let spread = if only { 0.0 } else { view.spread.max(0.0) / MM as f64 };
    let n = stack.copper.len().max(1);
    (0..n).map(|i| ((n - 1) as f64 / 2.0 - i as f64) * spread).collect()
}

impl<'a> Frame<'a> {
    /// `size` is that of the picture drawn, which has `share` pixels of the target to a side for each of its own.
    /// `tall` is how far parts reach below and above the middle of the board, in millimetres.
    pub fn new(scene: &'a Scene, view: &'a View, size: [u32; 2], share: u32, tall: [f64; 2]) -> Self {
        let only = view.mode == LayerMode::Only;
        let moved = moved(&scene.stack, view);
        let sight = Sight::new(scene, view, size, share);
        let saw = Saw::new(&scene.flat, view);
        let whole = !only && view.spread <= 0.0;
        let mut frame = Self {
            globals: Globals::new(scene, view, &sight, &moved, saw, share, tall),
            seen: Seen {
                min: [0; 2],
                max: [0; 2],
                small: 0.0,
            },
            detail: [0; 2],
            whole,
            barrels: !only && !scene.holes.is_empty(),
            scene,
            view,
            near: 0.0,
            sight,
            moved,
            saw,
        };
        frame.look();
        frame
    }

    /// Finds out which part of the board is in view, and how large it gets.
    fn look(&mut self) {
        let [top, bottom] = self.outer();
        // A few pixels more, for soft edges and lines drawn wider than they are.
        let slack = 4.0 * self.view.pixel_ratio.max(1.0) as f64;
        let r = self.scene.flat.bounds;
        let o = self.scene.flat.origin;
        let all = [[r.min.x - o.x, r.max.x - o.x], [r.min.y - o.y, r.max.y - o.y]].map(|v| v.map(to_mm));
        let (min, max) = self.sight.window([top, bottom], slack, all);
        self.near = self.sight.nearest(min, max, [top, bottom]);
        let nm = |v: f64| (v * MM as f64) as i64;
        self.seen = Seen {
            min: min.map(|v| nm(v) - 1),
            max: max.map(|v| nm(v) + 1),
            small: 1.2 * self.globals.ratio * (MM as f64 / self.near) as f32,
        };
        // Layers shine through each other when there are many, which hides more than a pixel's worth of corners.
        let shown = if self.whole {
            self.near
        } else {
            self.near.min(self.sight.scale) / 3.0
        };
        self.detail = [shown, self.near / 6.0].map(|s| board::Scene::level(s / MM as f64));
    }

    /// The heights of the outermost faces, wherever those are now.
    fn outer(&self) -> [f64; 2] {
        let [top, bottom] = self.scene.stack.faces();
        [top + self.moved[0], bottom + self.moved[self.moved.len() - 1]]
    }

    /// Pixels for each millimetre there, unless something this large is out of the picture or cut away.
    pub fn sees(&self, middle: DVec3, reach: f64) -> Option<f64> {
        if self.saw.is_some_and(|s| s.beyond(middle) > reach) {
            return None;
        }
        self.sight.sees(middle, reach)
    }

    /// How far a side's parts are moved when the board is pulled apart.
    pub fn lift(&self, side: Side) -> f64 {
        self.globals.lift[(side == Side::Bottom) as usize] as f64
    }

    /// Whether several layers show at once, each with results of its own.
    pub fn pulled(&self) -> bool {
        !self.whole && self.view.mode != LayerMode::Only
    }

    /// Those of some holes that are in view.
    pub fn holes(&self, all: &[Hole]) -> Vec<Hole> {
        let Seen { min, max, .. } = self.seen;
        let near = |h: &&Hole| {
            let r = (h.r + h.plating) as i64;
            (0..2).all(|i| {
                let [a, b] = [h.a[i] as i64, h.b[i] as i64];
                a.max(b) + r >= min[i] && a.min(b) - r <= max[i]
            })
        };
        all.iter().filter(near).copied().collect()
    }

    /// How barrels are drawn: from the inside in a whole board, and as they are when it is pulled apart.
    pub fn tubes(&self) -> Slot {
        Slot {
            grow: if self.whole { 0.0 } else { 1.0 },
            ..Default::default()
        }
    }

    /// The height at which something on some layers of copper, or on a side, is marked.
    pub fn mark_height(&self, copper: u32, side: Side) -> f32 {
        let up = self.sight.above();
        let [top, bottom] = self.outer();
        let n = self.coppers();
        let i = match copper {
            0 if side == Side::Bottom => return self.z(bottom),
            0 => return self.z(top),
            c if up => c.trailing_zeros() as usize,
            c => 31 - c.leading_zeros() as usize,
        };
        if i == 0 {
            self.z(top)
        } else if i + 1 >= n {
            self.z(bottom)
        } else {
            self.z(self.scene.stack.copper_at(i)[!up as usize] + self.moved[i])
        }
    }

    fn coppers(&self) -> usize {
        self.scene.stack.copper.len().min(COPPERS)
    }

    /// The place of a side's layer of some kind, if it shows.
    fn layer(&self, kind: LayerKind, side: Side) -> Option<usize> {
        let mut all = self.scene.flat.board.layers.iter().take(128);
        let i = all.position(|l| l.kind == kind && l.side == side)?;
        self.view.visible.contains(LayerId(i as u8)).then_some(i)
    }

    /// Heights in the shader are from the camera's centre.
    fn z(&self, z: f64) -> f32 {
        (z - self.sight.centre.z) as f32
    }
}
