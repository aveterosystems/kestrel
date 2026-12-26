//! Solving for the temperatures, in turn with the cooling that depends on them.

use rayon::prelude::*;

use super::air::{Near, radiated};
use super::body_air::carried;
use super::model::{BOTTOM, CABLE, CASE, EDGE, Face, Model, SINK, TOP};
use super::shares::spread_at;
use super::warm_air::Over;
use crate::control::Control;
use crate::equations::{self, Csr, Multigrid};
use crate::power::Lost;
use crate::setup::Setup;
use crate::{Failure, Problem};

/// How exactly the temperatures are solved for an answer, and while the currents still follow them.
pub(crate) const GOAL: f64 = 1e-6;
pub(crate) const ROUGH: f64 = 1e-4;

/// The share by which the board is warmed to see how its cooling follows.
const STEP: f64 = 0.01;

/// An answer to go on from.
pub(crate) struct State {
    pub rise: Vec<f64>,
    pub(super) grid: Option<Multigrid>,
}

/// What a face loses.
#[derive(Clone, Copy, Default)]
pub(crate) struct Cooling {
    /// W/K, counted from the room.
    pub each: f64,
    /// Watts that it does not lose because the air over it is warmer than that.
    pub back: f64,
}

impl Cooling {
    pub(super) fn watts(&self, rise: f64) -> f64 {
        self.each * rise - self.back
    }
}

impl Model {
    /// The first guess, from an earlier mesh when there is one.
    pub(crate) fn start(&self, old: Option<(&Model, &State)>) -> State {
        let mut rise = vec![0.0; self.size];
        if let Some((model, state)) = old {
            for ((s, first), (from, there)) in self.sheets().zip(model.sheets()) {
                let known = model.part_of((from, there), &state.rise);
                s.carry(from, known, &mut rise[first..first + s.free]);
            }
            // Holes and parts are the same in both, unless a layer was met by chance.
            if self.size - self.extras == model.size - model.extras {
                rise[self.extras..].copy_from_slice(&state.rise[model.extras..]);
            }
        }
        State { rise, grid: None }
    }

    /// Solves for the temperature rise. The cooling depends on the temperature, so it repeats.
    /// Gives the cooling it settled on. `last` is `GOAL` or `ROUGH`.
    pub(crate) fn solve(
        &self,
        setup: &Setup,
        copper: &[Lost],
        state: &mut State,
        last: f64,
        control: &Control,
    ) -> Result<Vec<Cooling>, Failure> {
        control.now("Solving the temperatures")?;
        let b = self.push(setup, copper);
        let watts: f64 = b.iter().sum();
        if watts > 0.0 && state.rise.iter().all(|&v| v == 0.0) {
            // As warm as an even board would be.
            state.rise.fill((watts / (2.0 * self.face_m2) / 12.0).min(200.0));
        }
        let mut known: f64 = b.iter().zip(&state.rise).map(|(b, t)| b * t).sum();
        // The first turns only need to be as good as the cooling they start from.
        let mut goal = 1e-2;
        for _ in 0..40 {
            let over = self.warm_air(setup, &state.rise, control)?;
            let cooling = self.cooling(setup, &state.rise, &over);
            if cooling.iter().all(|c| c.each <= 0.0) {
                return Err(Failure::Problems(vec![Problem::new(
                    "The board has no cooling. Set air flow, cooling or emissivity, then run again.",
                )]));
            }
            let (matrix, b) = self.with_cooling(setup, &cooling, &over, &state.rise, &b);
            // The mesh sets how hard the equations are, not the cooling, so one multigrid serves all.
            let grid = match state.grid.take() {
                Some(g) => g,
                None => Multigrid::new(&matrix, control)?,
            };
            let before = state.rise.clone();
            let done = equations::solve(&matrix, &grid, &b, &mut state.rise, goal, known, control);
            state.grid = Some(grid);
            let done = done?;
            known = known.max(done.energy);
            let top = state.rise.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let moved = state.rise.iter().zip(&before).map(|(a, b)| (a - b).abs());
            let moved = moved.fold(0.0, f64::max);
            if !top.is_finite() || top > 3000.0 {
                state.rise.fill(0.0);
                return Err(too_hot());
            }
            if goal == last && moved <= 10.0 * last * top || watts == 0.0 {
                return Ok(cooling);
            }
            // What is already as good as a loose goal asks can go straight to the last one.
            goal = if done.steps == 0 { last } else { last.max(goal * 1e-2) };
        }
        Err(Failure::NotSolved)
    }

    /// The equations with the cooling in them, and what is pushed in. Air and radiation carry more
    /// for each degree the warmer the board is. With that slope in the equations two or three turns
    /// are enough.
    pub(super) fn with_cooling(
        &self,
        setup: &Setup,
        cooling: &[Cooling],
        over: &Over,
        rise: &[f64],
        b: &[f64],
    ) -> (Csr<f64>, Vec<f64>) {
        let warmer: Vec<f64> = rise.iter().map(|t| t * (1.0 + STEP)).collect();
        let warmer = self.cooling(setup, &warmer, over);
        let mut matrix = self.base.clone();
        let mut b = b.to_vec();
        for ((f, c), more) in self.faces.iter().zip(cooling).zip(warmer) {
            let slope = (more.each - c.each).max(0.0) / STEP;
            matrix.add_diagonal(f.value as usize, c.each + slope);
            b[f.value as usize] += c.back + slope * rise[f.value as usize];
        }
        (matrix, b)
    }

    /// Watts pushed into every value.
    pub(super) fn push(&self, setup: &Setup, copper: &[Lost]) -> Vec<f64> {
        let mut b = vec![0.0; self.size];
        for (p, part) in setup.parts.iter().zip(&self.parts) {
            match &part.inside {
                Some(inside) => b[inside.value] += p.watts,
                None => part.under.iter().for_each(|&(i, w)| b[i as usize] += w * p.watts),
            }
        }
        for &(layer, at, watts) in copper {
            let (s, first) = &self.copper[layer];
            spread_at(s, at)
                .into_iter()
                .for_each(|(i, w)| b[first + i as usize] += w * watts);
        }
        b
    }

    /// The air that lies over the board, for a given temperature rise.
    pub(super) fn warm_air(&self, setup: &Setup, rise: &[f64], control: &Control) -> Result<Over, Failure> {
        let patches = [TOP, BOTTOM].map(|way| self.patch(way, rise));
        self.air.over(&setup.air, patches, self.length, rise, control)
    }

    /// What every face loses, for a given temperature rise.
    pub(super) fn cooling(&self, setup: &Setup, rise: &[f64], over: &Over) -> Vec<Cooling> {
        let air = &setup.air;
        let one = |f: &Face| {
            if f.way == CABLE {
                return self.wire_takes(f, setup, rise);
            }
            if f.way == SINK {
                return self.sink_takes(f, setup, rise);
            }
            let (near, seen) = self.air_on(f, setup, over, rise);
            let rise = rise[f.value as usize];
            // The surface is a little cooler than the value inside.
            let mut surface = rise;
            let mut out = Cooling::default();
            for _ in 0..3 {
                let h = near.film + seen * radiated(air, air.ambient_c + surface);
                let through = f.m2 / (1.0 + h * f.inner);
                out = Cooling {
                    each: h * through,
                    back: near.film * near.kelvin * through,
                };
                surface = rise - out.watts(rise) * f.inner / f.m2.max(f64::MIN_POSITIVE);
            }
            out
        };
        self.faces.par_iter().map(one).collect()
    }

    /// What the air does to a face, and the share of it that radiates.
    fn air_on(&self, face: &Face, setup: &Setup, over: &Over, rise: &[f64]) -> (Near, f64) {
        let edge = Near {
            film: over.edge,
            kelvin: 0.0,
        };
        if face.way == EDGE {
            return (edge, 1.0);
        }
        if face.way != CASE {
            return (self.air.at(over, face.way, face.value), 1.0);
        }
        let mut insides = self.parts.iter().filter_map(|p| p.inside.as_ref());
        let own = insides.find(|i| i.value == face.value as usize);
        let Some(case) = own.and_then(|i| i.case.as_ref()) else {
            return (edge, 1.0);
        };
        let way = if case.down { BOTTOM } else { TOP };
        let (mut around, mut film, mut back) = (0.0, 0.0, 0.0);
        for &(i, share) in &case.around {
            let near = self.air.at(over, way, i);
            around += share * rise[i as usize];
            film += share * near.film;
            back += share * near.film * near.kelvin;
        }
        let kelvin = back / film.max(f64::MIN_POSITIVE);
        let near = carried(
            &setup.air,
            case,
            rise[face.value as usize],
            around,
            Near { film, kelvin },
        );
        (near, case.seen)
    }
}

pub(crate) fn too_hot() -> Failure {
    Failure::Problems(vec![Problem::new(
        "Too much heat for this cooling. Lower the power or current, or add cooling, then run again.",
    )])
}
