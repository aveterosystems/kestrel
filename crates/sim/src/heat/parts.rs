//! Heat that parts give off, through their pads into the copper.

use ecad_model::{Board, PadKind, Point, Rect};
use i_overlay::core::fill_rule::FillRule;

use super::building::{Builder, tied};
use super::model::{CASE, Face, Heated};
use super::shares::{merge, spread};
use crate::copper::{self, Outlines};
use crate::mesh::quadrature_or_full;
use crate::power::find_part;
use crate::setup::PartHeat;
use crate::stack::{CopperLayer, Stack};
use crate::{Failure, Problem};

impl Builder<'_> {
    /// Adds the parts that give off heat.
    pub(super) fn add_parts(&mut self, board: &Board) -> Result<Vec<Heated>, Failure> {
        let parts = self.setup.parts.iter();
        parts.map(|p| self.add_part(board, p)).collect()
    }

    fn add_part(&mut self, board: &Board, part: &PartHeat) -> Result<Heated, Failure> {
        let pads = part_pads(board, &self.shape.stack, &part.part);
        let under = self.under(&pads).ok_or_else(|| {
            Failure::Problems(vec![Problem::new(format!(
                "The pads of {} hold no copper, so its heat has nowhere to go.",
                part.part
            ))])
        })?;
        let bounds = Rect::around(pads.iter().flat_map(|(_, r)| r).flatten().copied());
        let box_m2 = (bounds.max.x - bounds.min.x) as f64 * (bounds.max.y - bounds.min.y) as f64 * 1e-18;
        let junction = part.junction_to_board.map(|ohms| {
            let node = self.size as u32;
            self.size += 1;
            for &(i, w) in &under {
                self.entries.extend(tied(i, node, w / ohms));
            }
            if let Some(ohms) = part.junction_to_case {
                let m2 = part.case_mm2.map_or(box_m2, |a| a * 1e-6);
                self.faces.push(Face {
                    value: node,
                    m2,
                    inner: ohms * m2,
                    way: CASE,
                });
            }
            node as usize
        });
        Ok(Heated {
            name: part.part.clone(),
            junction,
            under,
            at: Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2),
        })
    }

    /// The copper values under some pads, each with its share of their area. `None` without any.
    fn under(&self, pads: &[(usize, Outlines)]) -> Option<Vec<(u32, f64)>> {
        let mut under: Vec<(u32, f64)> = Vec::new();
        for (layer, rings) in pads {
            let (s, first) = &self.copper[*layer];
            s.overlay(rings, |i, clip| {
                let cell = &s.cells[i];
                let sq = s.square(cell);
                for (at, w) in quadrature_or_full(clip, sq) {
                    if s.alone(i) || cell.holds(sq, at) {
                        let near = spread(s, cell.nodes, at).into_iter();
                        under.extend(near.map(|(j, v)| (*first as u32 + j, v * w * sq.side * sq.side)));
                    }
                }
            });
        }
        merge(&mut under);
        let total: f64 = under.iter().map(|u| u.1).sum();
        under.iter_mut().for_each(|u| u.1 /= total);
        (total > 0.0).then_some(under)
    }
}

/// The copper outlines of a part's pads, by layer.
pub(super) fn part_pads(board: &Board, stack: &Stack, part: &str) -> Vec<(usize, Outlines)> {
    let Some(fp) = find_part(board, part) else {
        return vec![];
    };
    let one = |(l, c): (usize, &CopperLayer)| {
        let mut rings = Outlines::new();
        for p in fp
            .pads
            .iter()
            .filter(|p| p.kind != PadKind::Unplated && p.layers.contains(c.id))
        {
            copper::pad(fp, p, &mut rings);
        }
        (!rings.is_empty()).then(|| (l, copper::join(&rings, FillRule::NonZero)))
    };
    stack.copper.iter().enumerate().filter_map(one).collect()
}
