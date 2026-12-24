//! One face of the whole board as it is made: copper under mask and printing, with what shines through from below.

use ecad_model::*;

use super::{
    Frame,
    plan::{Cover, Face, NONE, Plan, Slot, holes},
};
use crate::{
    board::{Light, Painting},
    three::{
        stack::{PASTE, PLATING},
        view::Quality,
    },
};

impl Frame<'_> {
    pub(super) fn outside(&self, plan: &mut Plan, side: Side, light: Option<&Light>, painting: Option<&Painting>) {
        let up = side == Side::Top;
        let n = self.coppers();
        let i = if up { 0 } else { n.saturating_sub(1) };
        let z = self.scene.stack.faces()[!up as usize];
        let (a, mut b) = self.surface(plan, side, i, z);
        if let Some(l) = self.layer(LayerKind::Paste, side).filter(|_| self.view.paste) {
            b[2] = self.drawing(plan, l, z + if up { PASTE } else { -PASTE });
        }
        let c = light.map_or([NONE; 4], |light| self.gilding(plan, light, up, i, z));
        let painting = painting.filter(|_| n > 0);
        let d = painting.map_or([NONE; 4], |p| self.paint(plan, p, i, z, a[0], 1.0));
        plan.faces.push(Face {
            z: self.z(z),
            side: if up { 1.0 } else { -1.0 },
            coarse: 0.0,
            layer: i as u32,
            a,
            b,
            c,
            d,
        });
    }

    /// Mask, printing, copper and holes, as the first two groups of a face have them.
    fn surface(&self, plan: &mut Plan, side: Side, i: usize, z: f64) -> ([u8; 4], [u8; 4]) {
        let (mut a, mut b) = ([NONE; 4], [NONE; 4]);
        let through = Slot {
            kinds: holes(1.0, 0.0),
            z: self.z(z),
            copper: if self.coppers() == 0 { 0 } else { 1 << i },
            ..Default::default()
        };
        let open = self.layer(LayerKind::Mask, side);
        a[1] = open.map_or(NONE, |l| self.drawing(plan, l, z));
        let silk = self.layer(LayerKind::Silk, side);
        a[2] = silk.map_or(NONE, |l| self.drawing(plan, l, z));
        a[3] = plan.one(through, vec![Cover::Holes]);
        if !self
            .scene
            .stack
            .copper
            .get(i)
            .is_some_and(|l| self.view.visible.contains(*l))
        {
            return (a, b);
        }
        let (slot, what) = self.copper(i, z, 1.0);
        a[0] = plan.one(slot, what.clone());
        if self.view.quality == Quality::High {
            // The side of copper and its rounded edge under the mask, once a pixel is small enough to show them.
            let [top, bottom] = self.scene.stack.copper_at(i);
            if (top - bottom) * self.near * self.sight.slant() > 0.5 {
                let foot = self.z(if side == Side::Top { bottom } else { top });
                b[0] = plan.one(Slot { z: foot, ..slot }, what);
            }
            b[1] = a[0];
        }
        let covered = Slot {
            kinds: holes(0.0, 1.0),
            ..through
        };
        if open.is_some() {
            b[3] = plan.one(covered, vec![Cover::Holes]);
        } else {
            // Without mask nothing covers the holes of vias.
            plan.job(a[3], covered, vec![Cover::Holes]);
        }
        (a, b)
    }

    /// Lit copper on the face and below it, and lit barrels, as the third group of a face has them.
    fn gilding(&self, plan: &mut Plan, light: &Light, up: bool, i: usize, z: f64) -> [u8; 4] {
        let stack = &self.scene.stack;
        let mut c = [NONE; 4];
        let shown = |i: &usize| self.view.visible.contains(stack.copper[*i]);
        let here = Some(i).filter(|i| *i < self.coppers() && shown(i));
        if let Some((slot, what)) = here.and_then(|i| self.lit(light, i, z, 0.5)) {
            c[0] = plan.one(slot, what);
        }
        for k in (0..self.coppers()).filter(|k| *k != i && shown(k)) {
            let Some((slot, what)) = self.lit(light, k, stack.copper_at(k)[!up as usize], 0.4) else {
                continue;
            };
            if c[1] == NONE {
                c[1] = plan.channel();
            }
            let slot = Slot {
                coarse: 1.0,
                hard: 1.0,
                ..slot
            };
            plan.job(c[1], slot, what);
        }
        c[2] = plan.channel();
        self.rings(plan, c[2]);
        c
    }

    /// Lit barrels show through as a row of rings, close enough to look like one.
    fn rings(&self, plan: &mut Plan, channel: u8) {
        let stack = &self.scene.stack;
        let n = self.coppers();
        let [top, bottom] = stack.faces();
        let count = (((top - bottom) * self.near * self.sight.slant() / 6.0) as usize).clamp(4, 20);
        for k in 0..count {
            let at = top + (bottom - top) * k as f64 / (count - 1) as f64;
            let above = (0..n).rev().find(|i| stack.copper_at(*i)[0] >= at).unwrap_or(0);
            let below = (0..n).find(|i| stack.copper_at(*i)[1] <= at);
            let below = below.unwrap_or(n.saturating_sub(1));
            let ring = Slot {
                kinds: holes(1.0, 1.0),
                z: self.z(at),
                copper: 1 << above | 1 << below,
                grow: PLATING as f32,
                coarse: 1.0,
                ..Default::default()
            };
            plan.job(channel, ring, vec![Cover::LitHoles]);
        }
    }
}
