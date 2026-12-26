//! Heat that parts give off, through their pads into the copper.

use ecad_model::{Board, Footprint, Pad, PadKind, Point, Rect};
use i_overlay::core::fill_rule::FillRule;

use super::body::{Body, metal, pads};
use super::building::{Builder, tied};
use super::model::{Heated, Inside};
use super::network::{on_the_way, soldered, through_plastic, warmth};
use super::shares::{merge, spread};
use crate::copper::{self, Outlines};
use crate::mesh::quadrature_or_full;
use crate::power::find_part;
use crate::setup::PartHeat;
use crate::stack::{CopperLayer, Stack};
use crate::{Failure, Problem};

/// How warm a body is of which nothing more is known: heat that flows from the middle of a slab to its sides leaves it
/// half as warm on average as its middle.
const USUAL: f64 = 0.5;

/// Some copper: its values, each with its square metres.
pub(super) type Lumps = Vec<(u32, f64)>;

impl Builder<'_> {
    /// Adds the parts that give off heat.
    pub(super) fn add_parts(&mut self, board: &Board) -> Result<Vec<Heated>, Failure> {
        let parts = self.setup.parts.iter();
        parts.map(|p| self.add_part(board, p)).collect()
    }

    fn add_part(&mut self, board: &Board, part: &PartHeat) -> Result<Heated, Failure> {
        let nowhere = || {
            Failure::Problems(vec![Problem::new(format!(
                "The pads of {} have no copper, so heat can't flow out.",
                part.part
            ))])
        };
        let fp = find_part(board, &part.part).ok_or_else(nowhere)?;
        let on_copper = pads_on(fp, &self.shape.stack, |_| true);
        let mut under = self.all_lumps(&on_copper);
        let m2: f64 = under.iter().map(|u| u.1).sum();
        if m2 <= 0.0 {
            return Err(nowhere());
        }
        under.iter_mut().for_each(|u| u.1 /= m2);
        let bounds = Rect::around(on_copper.iter().flat_map(|(_, r)| r).flatten().copied());
        let body = Body::of(board, fp, part);
        let inside = match (&body, part.junction_to_board) {
            (None, None) => None,
            (Some(body), _) => Some(self.add_body(part, fp, body, &on_copper)),
            (None, Some(ohms)) => Some(self.add_figures(part, ohms, &under, &bounds)),
        };
        Ok(Heated {
            name: part.part.clone(),
            inside,
            under,
            at: Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2),
        })
    }

    /// A part of which only the data sheet's figures are known.
    fn add_figures(&mut self, part: &PartHeat, ohms: f64, under: &Lumps, bounds: &Rect) -> Inside {
        let node = self.add_value();
        let [to_chip, to_board] = on_the_way(ohms, 0.0, USUAL);
        self.join(node, under, 1.0 / to_board);
        if let Some(ohms) = part.junction_to_case {
            let [wide, long] = [bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y].map(|v| v as f64 * 1e-9);
            let m2 = part.case_mm2.map_or(wide * long, |a| a * 1e-6);
            self.add_face(node, m2, (ohms - to_chip).max(0.0) * m2);
        }
        Inside {
            value: node as usize,
            to_chip: Some(to_chip),
            case: None,
        }
    }

    /// A part whose body is known.
    fn add_body(&mut self, part: &PartHeat, fp: &Footprint, body: &Body, on_copper: &[(usize, Outlines)]) -> Inside {
        let node = self.add_value();
        let own: Outlines = on_copper
            .iter()
            .filter(|p| p.0 == self.face_layer(body))
            .flat_map(|p| p.1.clone())
            .collect();
        let (gap, mut case) = self.add_gap(body, &own, node);
        let top = body.top_m2();
        let warmth = part.metal_mm2.map_or(USUAL, |metal| warmth(metal * 1e-6, top));
        let known = part.junction_to_board.map(|ohms| on_the_way(ohms, gap, warmth));
        let to_board = known.map(|k| k[1]);

        let pads = pads(fp, &self.shape.stack);
        let joined = metal(&pads);
        let [metal, leads] = [true, false].map(|wanted| {
            let rings = pads_on(fp, &self.shape.stack, |p| joined(p) == wanted);
            self.all_lumps(&rings)
        });
        let sides = through_plastic(body.lead_sides(&pads, &joined));
        if metal.is_empty() {
            // The body lies halfway to the leads.
            self.join(node, &leads, to_board.map_or(2.0 * sides, f64::recip));
        } else {
            let m2 = metal.iter().map(|v| v.1).sum();
            self.join(node, &metal, to_board.map_or(soldered(m2), f64::recip));
            self.join(node, &leads, sides);
        }

        let to_chip = known.map(|k| k[0]);
        let inner = part.junction_to_case.zip(to_chip);
        let inner = inner.map_or(0.0, |(to_top, to_chip)| (to_top - to_chip).max(0.0));
        let mut m2 = part.case_mm2.map_or(top + body.sides_m2(), |a| a * 1e-6);
        if let Some(covered) = self.add_sink(&part.part, body, node, inner * top) {
            case.open(top - covered, body.sides_m2());
            m2 = (m2 - covered).max(0.0);
        }
        self.add_face(node, m2, inner * top);
        Inside {
            value: node as usize,
            to_chip,
            case: Some(case),
        }
    }

    pub(super) fn add_value(&mut self) -> u32 {
        self.size += 1;
        self.size as u32 - 1
    }

    /// Joins a value to some copper by so many W/K in all, evenly over its area.
    pub(super) fn join(&mut self, node: u32, copper: &Lumps, conduct: f64) {
        let all: f64 = copper.iter().map(|v| v.1).sum();
        for &(i, m2) in copper.iter().filter(|_| conduct > 0.0) {
            self.entries.extend(tied(i, node, conduct * m2 / all));
        }
    }

    pub(super) fn all_lumps(&self, pads: &[(usize, Outlines)]) -> Lumps {
        let mut lumps: Lumps = pads
            .iter()
            .flat_map(|(layer, rings)| self.lumps(*layer, rings))
            .collect();
        merge(&mut lumps);
        lumps
    }

    /// The copper of a layer under some outlines.
    pub(super) fn lumps(&self, layer: usize, rings: &Outlines) -> Lumps {
        let (s, first) = &self.copper[layer];
        let mut lumps = Lumps::new();
        s.overlay(rings, |i, clip| {
            let cell = &s.cells[i];
            let sq = s.square(cell);
            for (at, w) in quadrature_or_full(clip, sq) {
                if s.alone(i) || cell.holds(sq, at) {
                    let near = spread(s, cell.nodes, at).into_iter();
                    let m2 = w * (sq.side * 1e-9).powi(2);
                    lumps.extend(near.map(|(j, v)| (*first as u32 + j, v * m2)));
                }
            }
        });
        merge(&mut lumps);
        lumps
    }
}

/// The copper outlines of a part's pads, by layer.
pub(super) fn part_pads(board: &Board, stack: &Stack, part: &str) -> Vec<(usize, Outlines)> {
    find_part(board, part).map_or(vec![], |fp| pads_on(fp, stack, |_| true))
}

/// The copper outlines of some pads of a footprint, by layer.
pub(super) fn pads_on(fp: &Footprint, stack: &Stack, keep: impl Fn(&Pad) -> bool) -> Vec<(usize, Outlines)> {
    let one = |(l, c): (usize, &CopperLayer)| {
        let mut rings = Outlines::new();
        for p in fp
            .pads
            .iter()
            .filter(|p| p.kind != PadKind::Unplated && p.layers.contains(c.id) && keep(p))
        {
            copper::pad(fp, p, &mut rings);
        }
        (!rings.is_empty()).then(|| (l, copper::join(&rings, FillRule::NonZero)))
    };
    stack.copper.iter().enumerate().filter_map(one).collect()
}
