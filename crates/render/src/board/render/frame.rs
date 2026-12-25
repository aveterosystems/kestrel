//! What one picture is made of, and in how many passes.

use std::collections::BTreeSet;

use ecad_model::*;

use super::{
    Renderer,
    order::order,
    pieces::{Piece, pieces},
    seen::Draws,
};
use crate::{
    board::{LayerMode, Scene, Through, View, layers::copper_mask, paint::Painted},
    colour::{Colour, weaker},
    flat::{
        COMPOSITES,
        composite::{BATCH, Composite},
        globals::Globals,
        palette::{BOARD, LIT},
        seen::Seen,
    },
};

pub(super) struct Frame {
    pub seen: Seen,
    /// Which level of detail suits the zoom.
    pub detail: usize,
    /// How far the light has come, from 0 to 1.
    pub front: f32,
    /// Copper layers that show, one bit each.
    pub shown: u32,
    /// What each piece of a patch shows, in the order of the pieces.
    pub pieces: Vec<Seen>,
    /// Layers with something to draw, lowest first: first of the scene itself, then of each piece.
    pub base: Vec<(usize, Vec<Draws>)>,
    /// Lit layers, lowest first.
    pub lit: Vec<usize>,
    /// Painted layers, lowest first.
    pub painted: Vec<Painted>,
}

/// What one pass over the target puts there.
pub(super) enum Pass {
    /// Up to [`BATCH`] layers from this place on.
    Base(usize),
    /// The same for lit layers, where the glow is the first of all.
    Lit(usize),
    Painted,
}

impl Frame {
    /// Works out what is seen and what has to be drawn for it.
    pub fn new(renderer: &Renderer, scene: &Scene, view: &View, size: [u32; 2]) -> Self {
        let seen = |origin| Seen::new(&view.camera, view.width, view.pixel_ratio, origin, size);
        let over: Vec<Piece> = pieces(view).collect();
        let pieces: Vec<Seen> = over.iter().map(|p| seen(p.origin())).collect();
        let seen = seen(scene.origin);
        let detail = Scene::level(view.camera.scale);
        let order = order(&scene.board, view);
        let levels = &renderer.levels;
        let base = order.iter().filter(|&&l| levels[l] != [0.0; 2]);
        let base = base.map(|&l| {
            let areas = levels[l][1] > 0.0;
            let own = match &view.patch {
                Some(p) => seen.shown(scene, l, detail, areas, &p.patch.hidden),
                None => seen.layer(scene, l, detail, areas),
            };
            let over = over.iter().zip(&pieces);
            let over = over.map(|(p, seen)| seen.layer(&p.gpu.scene, l, detail, areas));
            (l, [own].into_iter().chain(over).collect::<Vec<_>>())
        });
        let layers = (0..128).map(LayerId).filter(|&l| view.shows(&scene.board, l));
        let shown = copper_mask(&scene.board, layers.collect());
        Self {
            front: renderer.front(view),
            base: base.filter(|(_, all)| all.iter().any(|d| !d.is_empty())).collect(),
            lit: renderer.lit_layers(scene, &order, shown),
            painted: renderer.painted_layers(scene, view, &order),
            seen,
            pieces,
            detail,
            shown,
        }
    }

    /// The glow of all lit copper takes one channel, below one for each lit layer.
    pub fn lit_channels(&self) -> usize {
        if self.lit.is_empty() { 0 } else { self.lit.len() + 1 }
    }

    /// How many masks the fullest pass needs.
    pub fn masks(&self) -> usize {
        let widest = self.base.len().max(self.lit_channels()).max(self.painted.len());
        widest.min(BATCH).div_ceil(4)
    }

    /// The passes that make the picture, in order.
    pub fn passes(&self) -> Vec<Pass> {
        let base = (0..self.base.len().max(1)).step_by(BATCH).map(Pass::Base);
        let lit = (0..self.lit_channels()).step_by(BATCH).map(Pass::Lit);
        let painted = (!self.painted.is_empty()).then_some(Pass::Painted);
        base.chain(lit).chain(painted).take(COMPOSITES).collect()
    }
}

impl Renderer {
    fn lit_layers(&self, scene: &Scene, order: &[usize], shown: u32) -> Vec<usize> {
        let Some(l) = &self.light else { return vec![] };
        let runs = l.light.runs.iter().filter(|r| r.1 & shown != 0).map(|r| r.0);
        let fills = l.light.fills(scene).map(|f| f.layer.0 as usize);
        // A part without pads has nothing to light, and all others still step back for it.
        let parts = (!l.light.parts.is_empty()).then_some(LIT);
        let on: BTreeSet<usize> = runs.chain(fills).chain(parts).collect();
        let bit = |l: usize| copper_mask(&scene.board, [LayerId(l as u8)].into_iter().collect());
        let shows = |l: usize| on.contains(&l) && (l == LIT || shown & bit(l) != 0);
        order.iter().copied().chain([LIT]).filter(|&l| shows(l)).collect()
    }

    fn painted_layers(&self, scene: &Scene, view: &View, order: &[usize]) -> Vec<Painted> {
        let Some(p) = &self.painting else { return vec![] };
        let on = |l: usize| {
            let mine = p.painting.layers.iter().filter(move |r| r.0.0 as usize == l);
            mine.filter(|r| match r.1 {
                Through::Nets => view.shows(&scene.board, r.0),
                _ => r.0 == view.active,
            })
        };
        // A board has at most 32 copper layers, and those beyond the nearest 16 would hardly show.
        let mut all: Vec<Painted> = order.iter().flat_map(|&l| on(l)).cloned().collect();
        all.drain(..all.len().saturating_sub(BATCH));
        all
    }

    /// How the masks of a pass are put together over what is there.
    pub(super) fn composite(&self, pass: &Pass, view: &View, globals: &Globals, frame: &Frame) -> Composite {
        match *pass {
            Pass::Base(first) => base(first, view, globals, frame),
            Pass::Lit(first) => {
                let layers = frame.lit.iter().map(|&l| weaker(globals.palette[l], self.lit_by));
                let all = [weaker(view.theme.glow, 0.9 * self.lit_by)].into_iter().chain(layers);
                let colours: Vec<Colour> = all.skip(first).take(BATCH).collect();
                let under = if first == 0 {
                    veil(view, (frame.front * 3.0).min(1.0) * self.lit_by)
                } else {
                    [0.0; 4]
                };
                Composite::over(under, &colours)
            }
            // Temperature covers the whole board, so there is nothing left to dim.
            Pass::Painted if frame.painted.iter().any(|p| p.1 == Through::Nets) => {
                Composite::over(veil(view, self.painted_by), &[])
            }
            Pass::Painted => Composite::default(),
        }
    }
}

/// Dims what lies below something that is picked out.
pub(super) fn veil(view: &View, by: f32) -> Colour {
    let dark = if view.mode == LayerMode::Only { 0.35 } else { 0.68 };
    let [r, g, b, _] = view.theme.ground;
    [r, g, b, dark * by]
}

/// Plain layers, the first of them over the ground and its grid.
fn base(first: usize, view: &View, globals: &Globals, frame: &Frame) -> Composite {
    let layers = frame.base.iter().skip(first).take(BATCH);
    // The bare board goes under the grid, and so not with the layers.
    let colour = |l: usize| if l == BOARD { [0.0; 4] } else { globals.palette[l] };
    let colours: Vec<Colour> = layers.clone().map(|l| colour(l.0)).collect();
    if first > 0 {
        return Composite::over([0.0; 4], &colours);
    }
    let mut out = Composite::over(view.theme.ground, &colours);
    if layers.clone().any(|l| l.0 == BOARD) {
        out.board = globals.palette[BOARD];
    }
    out.set_grid(view.grid, &view.camera, view.pixel_ratio, view.theme.grid);
    out
}
