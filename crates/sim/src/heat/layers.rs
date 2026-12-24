//! Heat from each copper layer to what lies above and below it.

use rayon::prelude::*;

use super::building::{Builder, tied};
use super::contact::{Touching, bond};
use super::fringe::add_fringe;
use super::model::{BOTTOM, Face, TOP};
use super::shares::areas;
use crate::Failure;
use crate::control::Control;
use crate::equations::Entry;

impl Builder<'_> {
    /// From each copper layer to what lies above and below it.
    pub(super) fn touch_layers(&mut self, control: &Control) -> Result<(), Failure> {
        let touched: Vec<_> = (0..self.copper.len())
            .into_par_iter()
            .map(|l| self.touch_layer(l, control))
            .collect::<Result<_, Failure>>()?;
        for (ties, open) in touched {
            self.loose.extend(ties);
            self.faces.extend(open);
        }
        Ok(())
    }

    fn touch_layer(&self, l: usize, control: &Control) -> Result<(Vec<Entry>, Vec<Face>), Failure> {
        control.check()?;
        let (mut ties, mut faces) = (Vec::new(), Vec::new());
        self.touch_copper(l, control, &mut ties, &mut faces)?;
        self.touch_bare(l, &mut ties, &mut faces);
        Ok((ties, faces))
    }

    /// Copper to the laminate it lies on, or to the air.
    fn touch_copper(
        &self,
        l: usize,
        control: &Control,
        ties: &mut Vec<Entry>,
        faces: &mut Vec<Face>,
    ) -> Result<(), Failure> {
        let (sheet, first) = &self.copper[l];
        let whole = &self.laminate;
        let k = self.setup.laminate.through;
        let touching = Touching::new(sheet, whole);
        for (plane, way) in [(self.planes.above[l], TOP), (self.planes.below[l], BOTTOM)] {
            control.check()?;
            let Some(plane) = plane else {
                let own = areas(sheet, None).into_iter().zip(*first as u32..);
                faces.extend(own.map(|(m2, value)| Face {
                    value,
                    m2,
                    inner: 0.0,
                    way,
                }));
                continue;
            };
            let half = self.planes.all[plane].half;
            // Laminate that conducts better sideways acts like thicker, even laminate.
            let apart = half * (self.setup.laminate.along / k).sqrt();
            let mut touching = touching.clone();
            add_fringe(sheet, whole, &self.shape.copper[l], apart, &mut touching);
            let firsts = [*first as u32, self.on_plane(plane, 0)];
            ties.extend(bond([sheet, whole], firsts, &touching, k / half));
        }
        Ok(())
    }

    /// Laminate to laminate, or to the air, where a layer has no copper.
    fn touch_bare(&self, l: usize, ties: &mut Vec<Entry>, faces: &mut Vec<Face>) {
        let k = self.setup.laminate.through;
        let half = |p: usize| self.planes.all[p].half;
        let mut open = |plane: usize, i: u32, m2: f64, way: usize| {
            faces.push(Face {
                value: self.on_plane(plane, i),
                m2,
                inner: half(plane) / k,
                way,
            })
        };
        let covered = areas(&self.laminate, Some(&self.shape.copper[l]));
        for (i, (all, covered)) in (0..).zip(self.everywhere.iter().zip(covered)) {
            let bare = (all - covered).max(0.0);
            match (self.planes.above[l], self.planes.below[l]) {
                (Some(a), Some(b)) => {
                    let far = half(a) + half(b) + self.shape.stack.copper[l].thickness;
                    ties.extend(tied(self.on_plane(a, i), self.on_plane(b, i), k / far * bare));
                }
                (Some(p), None) => open(p, i, bare, BOTTOM),
                (None, Some(p)) => open(p, i, bare, TOP),
                (None, None) => {}
            }
        }
    }
}
