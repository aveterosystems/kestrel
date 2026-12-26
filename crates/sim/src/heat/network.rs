//! The way of a part's heat from its chip through its body, to its pads, across the gap under it and to the air.
//!
//! One value stands for the body, on the way from the chip to the pads: halfway, or nearer to the chip when its metal is
//! known to be large. docs/SIMULATION.md says why that is enough, and where each figure comes from.

use std::collections::HashMap;

use i_overlay::core::overlay_rule::OverlayRule;

use super::body::Body;
use super::building::{Builder, tied};
use super::model::{BOTTOM, CASE, Case, Face, TOP};
use super::plated::SOLDER;
use super::shares::areas;
use crate::copper::{Outlines, combined};
use ecad_model::Side;

/// Metres of solder between a pad and what stands on it: half of a stencil of 0.10 to 0.15 mm.
const JOINT: f64 = 0.06e-3;
/// W/mK of air at 60 °C, by the same formula as in `air`.
// shortcut: the gap stays at 60 °C, which is 7 % off at 30 or 90 °C, until the equations take ties that change
const AIR: f64 = 0.0285;
/// W/m²K of radiation at 60 °C between two faces that shine like plastic and mask, 0.9: 4 σ T³ / (2 / 0.9 - 1).
const RADIATED: f64 = 6.9;
/// Kelvin metres per watt from the chip to its leads, for each metre of the body's sides they leave by. An SO-8 solved
/// apart in tests/so8_package.py: 89 K/W over 10 mm.
const LEADS: f64 = 0.9;

/// W/K from a body to pads of so many square metres that its metal is soldered to.
pub(super) fn soldered(m2: f64) -> f64 {
    m2 * SOLDER / JOINT
}

/// W/K from the metal in a body to leads that leave it over so many metres of its sides.
pub(super) fn through_plastic(metres: f64) -> f64 {
    metres / LEADS
}

/// How warm the body is on average, between its leads at 0 and its chip at 1, when metal of so many square metres
/// carries the heat outwards from the chip in a body of `whole`: a cylinder of one temperature inside a wider one
/// (Incropera and DeWitt, 3.26), summed over both.
pub(super) fn warmth(metal: f64, whole: f64) -> f64 {
    let share = (metal / whole).clamp(1e-6, 1.0 - 1e-6);
    (share - 1.0) / share.ln()
}

/// K/W from the chip to the body and from there to the board, so that the chip has `ohms` to a board of one temperature
/// with `gap` W/K straight from the body to the board: a t + b t / (1 + gap b t) = ohms. The body's own `warmth` is b,
/// and a the rest up to 1.
pub(super) fn on_the_way(ohms: f64, gap: f64, warmth: f64) -> [f64; 2] {
    let past = gap * warmth;
    let c = 1.0 - past * ohms;
    let all = 2.0 * ohms / (c + (c * c + 4.0 * (1.0 - warmth) * past * ohms).sqrt());
    [(1.0 - warmth) * all, warmth * all]
}

/// What solder mask and the plastic of a part radiate, of what a black face does.
const PLASTIC: f64 = 0.9;

/// W/m²K across air that does not move, between the board and a face that radiates `emissivity`.
fn across(metres: f64, emissivity: f64) -> f64 {
    let resist = |e: f64| 1.0 / PLASTIC + 1.0 / e - 1.0;
    AIR / metres + RADIATED * resist(PLASTIC) / resist(emissivity)
}

/// The board under a body: its values, each with its square metres.
struct Under {
    copper: Vec<(u32, f64)>,
    laminate: Vec<(u32, f64)>,
}

impl Builder<'_> {
    /// Joins the body at `node` to the board under it, between the pads. Gives the W/K that would cross the gap to a
    /// board of one temperature, and the body as the air sees it.
    pub(super) fn add_gap(&mut self, body: &Body, pads: &Outlines, node: u32) -> (f64, Case) {
        let down = body.side == Side::Bottom;
        let all = self.board_under(&body.outline, down);
        let total: f64 = all.copper.iter().chain(&all.laminate).map(|v| v.1).sum();
        let around = all.copper.iter().chain(&all.laminate);
        let around = around.map(|&(i, m2)| (i, m2 / total)).collect();
        let mut gap = 0.0;
        if let Some(off) = body.off {
            let open = combined(&body.outline, pads, OverlayRule::Difference);
            // The air under a body does not move, so the board there has only the body.
            self.cover(&all, down);
            gap = self.bridge(&open, off + JOINT, PLASTIC, node, down);
        }
        let mut case = Case {
            size: 0.0,
            seen: 0.0,
            down,
            around,
        };
        case.open(body.top_m2(), body.sides_m2());
        (gap, case)
    }

    /// Takes a piece of the board from the open air, and joins it to a face at `node` that lies so many metres over its
    /// copper.
    pub(super) fn shade(&mut self, rings: &Outlines, metres: f64, emissivity: f64, node: u32, down: bool) {
        self.cover(&self.board_under(rings, down), down);
        self.bridge(rings, metres, emissivity, node, down);
    }

    /// Joins the board to a face at `node` across the air between them. Gives the W/K.
    fn bridge(&mut self, rings: &Outlines, metres: f64, emissivity: f64, node: u32, down: bool) -> f64 {
        let open = self.board_under(rings, down);
        let (raised, inner) = self.surface(down);
        let mut gap = 0.0;
        for (values, deeper, inner) in [(open.copper, 0.0, 0.0), (open.laminate, raised, inner)] {
            let film = across(metres + deeper, emissivity);
            for (i, m2) in values {
                gap += film * m2;
                self.entries.extend(tied(i, node, m2 / (1.0 / film + inner)));
            }
        }
        gap
    }

    /// The face of a part's body, `inner` m²K/W from its value.
    pub(super) fn add_face(&mut self, node: u32, m2: f64, inner: f64) {
        self.faces.push(Face {
            value: node,
            m2,
            inner,
            way: CASE,
        });
    }

    /// The copper layer a body stands on.
    pub(super) fn face_layer(&self, body: &Body) -> usize {
        if body.side == Side::Bottom {
            self.copper.len() - 1
        } else {
            0
        }
    }

    /// The outermost plane of laminate on one side, and whether it covers the copper there.
    fn outermost(&self, down: bool) -> (Option<usize>, bool) {
        let bare = self.shape.stack.bare[down as usize] > 0.0;
        let copper = self.copper.len() - 1;
        let plane = match (down, bare) {
            (false, true) => self.planes.above[0],
            (false, false) => self.planes.below[0],
            (true, true) => self.planes.below[copper],
            (true, false) => self.planes.above[copper],
        };
        (plane, bare)
    }

    /// How far bare laminate lies below the copper's face, in metres, and m²K/W from its plane to its face.
    fn surface(&self, down: bool) -> (f64, f64) {
        let layer = if down { self.copper.len() - 1 } else { 0 };
        let (plane, bare) = self.outermost(down);
        let half = plane.map_or(0.0, |p| self.planes.all[p].half);
        let copper = self.shape.stack.copper[layer].thickness;
        (if bare { 0.0 } else { copper }, half / self.setup.laminate.through)
    }

    fn board_under(&self, rings: &Outlines, down: bool) -> Under {
        let layer = if down { self.copper.len() - 1 } else { 0 };
        let (plane, covered) = self.outermost(down);
        let copper = &self.shape.copper[layer];
        let part = |rule| if covered { vec![] } else { combined(rings, copper, rule) };
        let bare = if covered {
            rings.clone()
        } else {
            part(OverlayRule::Difference)
        };
        let laminate = plane.map_or(vec![], |p| {
            let shares = areas(&self.laminate, Some(&bare)).into_iter().zip(0..);
            shares
                .filter(|s| s.0 > 0.0)
                .map(|(m2, i)| (self.on_plane(p, i), m2))
                .collect()
        });
        Under {
            copper: self.lumps(layer, &part(OverlayRule::Intersect)),
            laminate,
        }
    }

    /// Takes the board under a body from the open air.
    fn cover(&mut self, under: &Under, down: bool) {
        let way = if down { BOTTOM } else { TOP };
        let mut hidden: HashMap<u32, f64> = under.copper.iter().chain(&under.laminate).copied().collect();
        for f in self.faces.iter_mut().filter(|f| f.way == way) {
            if let Some(m2) = hidden.remove(&f.value) {
                f.m2 = (f.m2 - m2).max(0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_sheet_figure_holds_to_a_board_of_one_temperature() {
        for (ohms, gap) in [(89.0, 0.0), (89.0, 0.0024), (30.0, 0.06), (1.0, 0.02)] {
            for warmth in [0.3, 0.5, 0.8] {
                let [a, b] = on_the_way(ohms, gap, warmth);
                assert!(
                    (a + b / (1.0 + gap * b) - ohms).abs() < 1e-9 * ohms,
                    "{ohms} {gap} {warmth}"
                );
                assert!((b / (a + b) - warmth).abs() < 1e-9);
            }
        }
        assert_eq!(on_the_way(80.0, 0.0, 0.5), [40.0; 2]);
    }

    /// Rings of a disc whose metal reaches a part of the way out, summed one by one.
    #[test]
    fn metal_spreads_the_warmth_over_the_body() {
        for reach in [0.1f64, 0.5, 0.9] {
            let ring = |i: i32| {
                let r = (f64::from(i) + 0.5) / 1e5;
                2.0 * r * if r < reach { 1.0 } else { r.ln() / reach.ln() } / 1e5
            };
            let sum: f64 = (0..100_000).map(ring).sum();
            assert!((warmth(reach * reach, 1.0) - sum).abs() < 1e-5, "{reach}");
        }
    }

    /// The SO-8 of tests/so8_package.py, which sends 10.5 % across its gap when the board has one temperature.
    #[test]
    fn a_package_shares_its_heat_as_the_one_solved_apart() {
        let gap = across(0.245e-3, PLASTIC) * 20e-6;
        let [x, _] = on_the_way(89.2, gap, 0.5);
        let share = gap / (gap + 1.0 / x);
        assert!((share - 0.105).abs() < 0.01, "{share}");
    }
}
