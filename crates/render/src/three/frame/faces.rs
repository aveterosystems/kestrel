//! The faces of the board that show, and what each is made of.

use ecad_model::*;

use super::{
    Frame,
    copper::AREAS,
    plan::{Cover, Face, NONE, Plan, Slot, holes, kinds},
};
use crate::board::{LayerMode, Light, Painting};

impl Frame<'_> {
    /// Everything that goes into channels, and the faces that read them.
    pub fn plan(&self, light: Option<&Light>, painting: Option<&Painting>) -> Plan {
        let mut plan = Plan::default();
        if self.view.mode == LayerMode::Only {
            self.single(&mut plan, light, painting);
        } else if self.whole {
            if let Some(side) = self.facing() {
                self.outside(&mut plan, side, light, painting);
            }
        } else {
            self.apart(&mut plan, light, painting);
        }
        plan
    }

    /// The side the viewer sees. The far face is only ever seen from inside the board, so one is enough.
    fn facing(&self) -> Option<Side> {
        let [top, bottom] = self.scene.stack.faces();
        let above = self.sight.above();
        if above && self.sight.over(top) {
            Some(Side::Top)
        } else if !above && !self.sight.over(bottom) {
            Some(Side::Bottom)
        } else {
            None
        }
    }

    /// Every layer by itself, one above the other.
    fn apart(&self, plan: &mut Plan, light: Option<&Light>, painting: Option<&Painting>) {
        // With a net lit the rest has stepped back, and there may be dozens of layers.
        // Results over all of a layer need the edges of its copper, though.
        let coarse = painting.map_or(light.is_some(), |p| !p.covers()) as u8 as f32;
        for i in 0..self.coppers() {
            self.sheet(plan, i, coarse, light, painting);
        }
        // What is furthest is drawn first.
        let above = self.sight.above();
        let eye = self.sight.eye();
        plan.faces.sort_by(|a, b| {
            let far = |f: &Face| eye.map_or(if above { -f.z } else { f.z }, |e| (f.z - self.z(e)).abs());
            far(b).total_cmp(&far(a))
        });
    }

    /// One layer of copper with the mask and printing next to it.
    fn sheet(&self, plan: &mut Plan, i: usize, coarse: f32, light: Option<&Light>, painting: Option<&Painting>) {
        let stack = &self.scene.stack;
        let n = self.coppers();
        let visible = self.view.visible.contains(stack.copper[i]);
        let outer = match i {
            0 => Some(Side::Top),
            _ if i + 1 == n => Some(Side::Bottom),
            _ => None,
        };
        let z = stack.copper_at(i)[(i + 1 == n && n > 1) as usize] + self.moved[i];
        let copper = if visible {
            self.bored(plan, i, z, AREAS[0], coarse)
        } else {
            NONE
        };
        let mut flat = |kind| {
            let layer = outer.and_then(|s| self.layer(kind, s));
            layer.map_or(NONE, |l| self.drawing(plan, l, z))
        };
        let (open, silk) = (flat(LayerKind::Mask), flat(LayerKind::Silk));
        if [copper, open, silk] == [NONE; 3] {
            return;
        }
        let lit = light.filter(|_| visible).and_then(|l| self.lit(l, i, z, 0.35));
        let lit = lit.map_or(NONE, |(slot, what)| plan.one(slot, what));
        // However many layers there are, all their glass together hides as much.
        let glass = 1.0 - 0.3f64.powf(1.0 / n as f64);
        let d = painting.map_or([NONE; 4], |p| self.paint(plan, p, i, z, copper, glass));
        plan.faces.push(Face {
            z: self.z(z),
            side: if self.sight.above() { 1.0 } else { -1.0 },
            coarse,
            layer: i as u32,
            a: [copper, open, silk, NONE],
            b: [NONE; 4],
            c: [lit, NONE, NONE, NONE],
            d,
        });
    }

    /// The active layer and nothing else.
    fn single(&self, plan: &mut Plan, light: Option<&Light>, painting: Option<&Painting>) {
        let stack = &self.scene.stack;
        let active = self.view.active;
        let Some(layer) = self.scene.flat.board.layers.get(active.0 as usize) else {
            return;
        };
        let index = stack.copper.iter().take(self.coppers()).position(|l| *l == active);
        let z = match (index, layer.side) {
            (Some(i), _) => stack.copper_at(i)[(i + 1 == stack.copper.len() && i > 0) as usize],
            (None, Side::Bottom) => stack.faces()[1],
            _ => stack.faces()[0],
        };
        let (mut a, mut c, mut d) = ([NONE; 4], [NONE; 4], [NONE; 4]);
        if let Some(i) = index {
            a[0] = self.bored(plan, i, z, AREAS[1], 0.0);
            if let Some((slot, what)) = light.and_then(|l| self.lit(l, i, z, 0.6)) {
                c[0] = plan.one(slot, what);
            }
            if let Some(p) = painting {
                d = self.paint(plan, p, i, z, a[0], 1.0);
            }
        } else {
            a[0] = self.drawing(plan, active.0 as usize, z);
        }
        plan.faces.push(Face {
            z: self.z(z),
            side: if self.sight.above() { 1.0 } else { -1.0 },
            coarse: 0.0,
            layer: 0,
            a,
            b: [NONE; 4],
            c,
            d,
        });
    }

    /// The copper of a layer without what is drilled out of it.
    fn bored(&self, plan: &mut Plan, i: usize, z: f64, areas: f32, coarse: f32) -> u8 {
        let (slot, what) = self.copper(i, z, areas);
        let slot = Slot { coarse, ..slot };
        let channel = plan.one(slot, what);
        let bore = Slot {
            kinds: holes(1.0, 1.0),
            ..slot
        };
        plan.job(channel, bore, vec![Cover::Bore]);
        channel
    }

    /// A layer without copper.
    pub(super) fn drawing(&self, plan: &mut Plan, layer: usize, z: f64) -> u8 {
        let slot = Slot {
            kinds: kinds(1.0),
            z: self.z(z),
            ..Default::default()
        };
        plan.one(slot, vec![Cover::Layer(layer)])
    }
}
