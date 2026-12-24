//! Copper of one layer: plain, lit, or with results.

use super::{
    Frame,
    plan::{Cover, NONE, Paint, Plan, Slot, kinds},
};
use crate::{
    board::{LayerMode, Light, Painting, Through, paint::Painted},
    flat::palette::{LIT, THROUGH, VIAS},
};

/// How strongly filled areas show with layers pulled apart and with one alone,
/// or they would hide every layer below them.
pub const AREAS: [f32; 2] = [0.32, 0.6];

impl Frame<'_> {
    /// All copper of a layer.
    pub(super) fn copper(&self, i: usize, z: f64, areas: f32) -> (Slot, Vec<Cover>) {
        let slot = Slot {
            kinds: kinds(areas),
            z: self.z(z),
            copper: 1u32 << i,
            ..Default::default()
        };
        let layer = self.scene.stack.copper[i].0 as usize;
        (
            slot,
            vec![Cover::Layer(layer), Cover::Layer(THROUGH), Cover::Layer(VIAS)],
        )
    }

    /// Lit copper of a layer, if the net has any there.
    pub(super) fn lit(&self, light: &Light, i: usize, z: f64, areas: f32) -> Option<(Slot, Vec<Cover>)> {
        let id = self.scene.stack.copper[i];
        let bit = 1u32 << i;
        let own = |r: &(usize, u32, _)| r.1 & bit != 0 && (r.0 == LIT || r.0 == id.0 as usize);
        let areas_here = light.fills.iter().any(|&f| self.scene.flat.fills[f].layer == id);
        if !areas_here && !light.runs.iter().any(own) {
            return None;
        }
        let field = light.field.as_ref();
        let plane = field.and_then(|f| f.layers.iter().position(|l| *l == id));
        let slot = Slot {
            kinds: [1.0, 1.0, 1.0, areas, 0.0, 0.0, 0.0, 0.0],
            z: self.z(z),
            copper: bit,
            plane: plane.unwrap_or(0) as f32,
            ..Default::default()
        };
        Some((slot, vec![Cover::Lit(id, bit)]))
    }

    /// The results of a copper layer for a face that looks at it. `copper` is its channel, and `glass` is how solid
    /// the rest stays when pulled apart.
    pub(super) fn paint(&self, plan: &mut Plan, p: &Painting, i: usize, z: f64, copper: u8, glass: f64) -> [u8; 4] {
        let runs = self.results(p, i);
        let Some(first) = runs.first() else { return [NONE; 4] };
        let board = first.1 == Through::Board;
        let kept = match first.1 {
            Through::Board => NONE,
            Through::Copper => {
                let (slot, what) = self.copper(i, z, 1.0);
                plan.one(slot, what)
            }
            Through::Nets => {
                let Some((slot, _)) = self.lit(&p.net, i, z, 1.0) else {
                    return [NONE; 4];
                };
                // No light travels along it.
                let slot = Slot { plane: -1.0, ..slot };
                plan.one(slot, vec![Cover::Painted(self.scene.stack.copper[i], 1 << i)])
            }
        };
        let wanted = runs.iter().filter(|r| r.1 != Through::Copper || copper != NONE);
        let slot = |r: &&Painted| (self.squares(r.1, board, copper, z), r.2.clone());
        plan.paints.push(Paint {
            runs: wanted.map(slot).collect(),
        });
        let solid = if board { (glass * 255.0) as u8 } else { 0 };
        [plan.paints.len() as u8 - 1, board as u8, solid, kept]
    }

    /// The runs of squares that belong to a copper layer.
    fn results<'p>(&self, p: &'p Painting, i: usize) -> Vec<&'p Painted> {
        let copper = &self.scene.stack.copper;
        let covers = |i: usize| {
            let mut on = p.layers.iter().filter(move |r| r.0 == copper[i]);
            on.find(|r| r.1 == Through::Board)
        };
        let shown = self.view.mode == LayerMode::Only || self.view.visible.contains(copper[i]);
        let own = p.layers.iter().filter(|r| r.0 == copper[i]);
        let mut runs: Vec<_> = own.filter(|r| shown || r.1 == Through::Board).collect();
        if self.whole && covers(i).is_none() {
            // The laminate is about as warm at the nearest layer that has an answer.
            let near = (0..self.coppers()).filter_map(|k| Some((k.abs_diff(i), covers(k)?)));
            runs.splice(..0, near.min_by_key(|n| n.0).map(|n| n.1));
        }
        runs
    }

    /// How squares of results are drawn: as strongly as on the 2D canvas, and kept to copper where they have to be.
    fn squares(&self, through: Through, board: bool, copper: u8, z: f64) -> Slot {
        // Areas are drawn weaker where more shows below them, but results belong to all of their copper.
        let areas = match self.view.mode {
            LayerMode::Only => AREAS[1],
            _ if self.whole => 1.0,
            _ => AREAS[0],
        };
        // Copper alone only gets its strength on the face.
        let (strength, kept) = match through {
            Through::Board => (0.9, NONE),
            Through::Copper if board => (0.9, copper),
            _ => (1.0, NONE),
        };
        let whole = (through == Through::Board) as u8 as f32;
        Slot {
            kinds: [strength, whole, kept as f32, 1.0 / areas, 0.0, 0.0, 0.0, 0.0],
            z: self.z(z),
            coarse: self.pulled() as u8 as f32,
            ..Default::default()
        }
    }
}
