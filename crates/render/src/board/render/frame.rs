//! What one picture is made of, and in how many passes.

use std::collections::BTreeSet;

use ecad_model::*;

use super::{
    Renderer,
    globals::palette,
    order::order,
    pieces::{Piece, pieces},
    seen::Draws,
    tints::{GLOW, Share, share},
    upload::GpuPainting,
};
use crate::{
    board::{
        LayerMode, Scene, Through, View,
        layers::{copper_mask, is_copper},
        paint::Painted,
    },
    colour::{Colour, weaker},
    flat::{
        COMPOSITES,
        composite::{BATCH, Composite},
        globals::Globals,
        palette::{BOARD, LIT, THROUGH, VIAS},
        seen::Seen,
    },
};

/// How far copper steps back for a result over it: at 1 it would be gone.
const BACK: f32 = 0.8;

/// How many times its own strength copper hides of what is below it, so that weak copper looks solid and dark rather
/// than see-through, and layers do not mix into a haze.
const COPPER_HIDES: f32 = 3.0;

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
    /// How they are shared out among passes.
    pub base_shares: Vec<Share>,
    /// How many of those passes lie under the room that is shaded, if any is.
    pub shaded_after: Option<usize>,
    /// Lit layers, lowest first.
    pub lit: Vec<usize>,
    /// How those are, with a place for the glow of all lit copper before them.
    pub lit_shares: Vec<Share>,
    /// Painted layers, lowest first.
    pub painted: Vec<Painted>,
    pub is_traced: bool,
}

/// What one pass over the target puts there.
pub(super) enum Pass {
    Base(Share),
    /// Lit layers, where the glow is the first of all.
    Lit(Share),
    Painted,
    Shading,
    /// The line round a whole net.
    Trace,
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
        let base: Vec<_> = base.filter(|(_, all)| all.iter().any(|d| !d.is_empty())).collect();
        let lit = renderer.lit_layers(scene, &order, shown);
        let tinted = renderer.tinted_layers(view);
        let mut base_shares = share(base.iter().map(|l| l.0), &tinted);
        let mut shaded_after = None;
        if view.shading.is_some() {
            // It lies over what is below the active layer and under its copper, which takes a pass on either side.
            let active = view.active.0 as usize;
            let under: Vec<usize> = order.iter().copied().take_while(|&l| l != active).collect();
            let below = base.partition_point(|l| under.contains(&l.0));
            base_shares = share(base[..below].iter().map(|l| l.0), &tinted);
            shaded_after = Some(base_shares.len());
            base_shares.extend(
                share(base[below..].iter().map(|l| l.0), &tinted)
                    .into_iter()
                    .map(|s| Share {
                        places: s.places.start + below..s.places.end + below,
                        ..s
                    }),
            );
        }
        if base_shares.is_empty() {
            base_shares.push(Share::default());
        }
        // The glow of all lit copper takes one place, below one for each lit layer.
        let glow = (!lit.is_empty()).then_some(GLOW);
        let lit_shares = share(
            glow.into_iter().chain(lit.iter().copied()),
            &renderer.tinted_lit(scene, view),
        );
        Self {
            front: renderer.front(view),
            base,
            base_shares,
            shaded_after,
            lit,
            lit_shares,
            painted: renderer.painted_layers(scene, view, &order),
            is_traced: renderer.trace.is_some(),
            seen,
            pieces,
            detail,
            shown,
        }
    }

    /// How many masks the fullest pass needs, and how many pictures of coloured copper.
    pub fn masks(&self) -> [usize; 2] {
        let shares = || self.base_shares.iter().chain(&self.lit_shares);
        let shaded = usize::from(self.shaded_after.is_some() || self.is_traced);
        let widest = shares()
            .map(|s| s.places.len())
            .chain([self.painted.len(), shaded])
            .max();
        let tints = shares().map(|s| s.tinted.len()).max();
        [widest.unwrap_or(0).div_ceil(4), tints.unwrap_or(0)]
    }

    /// The passes that make the picture, in order.
    pub fn passes(&self) -> Vec<Pass> {
        let mut base: Vec<Pass> = self.base_shares.iter().cloned().map(Pass::Base).collect();
        if let Some(after) = self.shaded_after {
            // The first pass brings the ground, which hides whatever comes before it.
            base.insert(after.max(1), Pass::Shading);
        }
        let lit = self.lit_shares.iter().cloned().map(Pass::Lit);
        let painted = (!self.painted.is_empty()).then_some(Pass::Painted);
        let trace = self.is_traced.then_some(Pass::Trace);
        base.into_iter()
            .chain(lit)
            .chain(painted)
            .chain(trace)
            .take(COMPOSITES)
            .collect()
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
    pub(super) fn composite(
        &self,
        pass: &Pass,
        board: &Board,
        view: &View,
        globals: &Globals,
        frame: &Frame,
    ) -> Composite {
        match pass {
            Pass::Base(share) => {
                let mut out = base(share, board, view, globals, frame);
                out.set_tints(
                    &share.tinted,
                    1.0 - self.back(view, frame.front),
                    self.greyed(view, frame.front),
                );
                out
            }
            Pass::Lit(share) => {
                let palette = palette(board, view);
                let layers = frame.lit.iter().map(|&l| weaker(palette[l], self.lit_by));
                let glow = if self.is_light_traced() { 0.0 } else { 0.9 * self.lit_by };
                let all = [weaker(view.theme.glow, glow)].into_iter().chain(layers);
                let colours: Vec<Colour> = all.skip(share.places.start).take(share.places.len()).collect();
                let mut out = Composite::over([0.0; 4], &colours);
                out.set_tints(&share.tinted, 1.0, 0.0);
                out
            }
            Pass::Painted | Pass::Shading | Pass::Trace => Composite::default(),
        }
    }

    /// How far everything that is not picked out goes back towards the bare board.
    pub(super) fn back(&self, view: &View, front: f32) -> f32 {
        // Temperature covers the whole board, so there is nothing left to dim.
        let nets = |p: &GpuPainting| p.painting.layers.iter().any(|l| l.1 == Through::Nets);
        let painted = if self.painting.as_ref().is_some_and(nets) {
            self.painted_by
        } else {
            0.0
        };
        (view.rest.by * self.lit(front)).max(BACK * painted)
    }

    /// How much everything that is not picked out has lost of its colour.
    pub(super) fn greyed(&self, view: &View, front: f32) -> f32 {
        if view.rest.grey { self.lit(front) } else { 0.0 }
    }

    /// How far the light has come up, from 0 to 1. The rest follows it.
    fn lit(&self, front: f32) -> f32 {
        (front * 3.0).min(1.0) * self.lit_by
    }
}

/// Plain layers, the first of them over the ground and its grid.
fn base(share: &Share, board: &Board, view: &View, globals: &Globals, frame: &Frame) -> Composite {
    let first = share.places.start;
    let layers = frame.base[share.places.clone()].iter();
    // The bare board goes under the grid, and so not with the layers.
    let colour = |l: usize| if l == BOARD { [0.0; 4] } else { globals.palette[l] };
    // The clearer the layer in front, the more of what is below it shows through all of it alike.
    let in_front = |l: usize| l == view.active.0 as usize || l == VIAS;
    let is_clear = |l: usize| in_front(l) && view.front < 1.0 && view.mode != LayerMode::Only;
    let clear = |l: usize| if is_clear(l) { view.front.max(0.0) } else { 1.0 };
    let colours: Vec<Colour> = layers.clone().map(|l| weaker(colour(l.0), clear(l.0))).collect();
    let under = if first == 0 { view.theme.ground } else { [0.0; 4] };
    let mut out = Composite::over(under, &colours);
    let copper = |l: usize| matches!(l, THROUGH | VIAS) || l < THROUGH && is_copper(board, LayerId(l as u8));
    // What is dimmed below the next layer has to show through its areas.
    let is_dim = matches!(view.mode, LayerMode::Dim(_));
    let seen_through = |l: usize| is_dim && l < THROUGH && view.is_next(board, LayerId(l as u8));
    let hides = layers.clone().map(|l| {
        if copper(l.0) && !is_clear(l.0) && !seen_through(l.0) {
            COPPER_HIDES
        } else {
            1.0
        }
    });
    out.set_hides(view.theme.board, hides);
    if first > 0 {
        return out;
    }
    if layers.clone().any(|l| l.0 == BOARD) {
        out.board = globals.palette[BOARD];
    }
    out.set_grid(view.grid, &view.camera, view.pixel_ratio, view.theme.grid);
    out
}
