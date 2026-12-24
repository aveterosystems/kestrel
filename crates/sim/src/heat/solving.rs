//! Solving for the temperatures, in turn with the cooling that depends on them.

use rayon::prelude::*;

use super::air::{films, radiated};
use super::model::{CASE, EDGE, Face, Model};
use super::shares::spread_at;
use crate::control::Control;
use crate::equations::{self, Csr, Multigrid};
use crate::power::Lost;
use crate::setup::Setup;
use crate::{Failure, Problem};

const GOAL: f64 = 1e-6;

/// The share by which the board is warmed to see how its cooling follows.
const STEP: f64 = 0.01;

/// An answer to go on from.
pub(crate) struct State {
    pub rise: Vec<f64>,
    grid: Option<Multigrid>,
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
    /// Gives the cooling it settled on.
    pub(crate) fn solve(
        &self,
        setup: &Setup,
        copper: &[Lost],
        state: &mut State,
        control: &Control,
    ) -> Result<Vec<f64>, Failure> {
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
            let cooling = self.cooling(setup, &state.rise);
            if cooling.iter().all(|&g| g <= 0.0) {
                return Err(Failure::Problems(vec![Problem::new(
                    "Nothing cools this board. Set some air flow, cooling or emissivity, then run again.",
                )]));
            }
            let (matrix, b) = self.with_cooling(setup, &cooling, &state.rise, &b);
            // The mesh sets how hard the equations are, not the cooling, so one multigrid serves all.
            let grid = match state.grid.take() {
                Some(g) => g,
                None => Multigrid::new(&matrix, control)?,
            };
            let before = state.rise.clone();
            let done = equations::solve(&matrix, &grid, &b, &mut state.rise, goal, known, control);
            state.grid = Some(grid);
            known = known.max(done?.energy);
            let top = state.rise.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let moved = state.rise.iter().zip(&before).map(|(a, b)| (a - b).abs());
            let moved = moved.fold(0.0, f64::max);
            if !top.is_finite() || top > 3000.0 {
                state.rise.fill(0.0);
                return Err(too_hot());
            }
            if goal == GOAL && moved <= 1e-5 * top || watts == 0.0 {
                return Ok(cooling);
            }
            goal = GOAL.max(goal * 1e-2);
        }
        Err(Failure::NotSolved)
    }

    /// The equations with the cooling in them, and what is pushed in. Air and radiation carry more
    /// for each degree the warmer the board is. With that slope in the equations two or three turns
    /// are enough.
    fn with_cooling(&self, setup: &Setup, cooling: &[f64], rise: &[f64], b: &[f64]) -> (Csr<f64>, Vec<f64>) {
        let warmer: Vec<f64> = rise.iter().map(|t| t * (1.0 + STEP)).collect();
        let warmer = self.cooling(setup, &warmer);
        let mut matrix = self.base.clone();
        let mut b = b.to_vec();
        for ((f, &g), more) in self.faces.iter().zip(cooling).zip(warmer) {
            let slope = (more - g).max(0.0) / STEP;
            matrix.add_diagonal(f.value as usize, g + slope);
            b[f.value as usize] += slope * rise[f.value as usize];
        }
        (matrix, b)
    }

    /// Watts pushed into every value.
    pub(super) fn push(&self, setup: &Setup, copper: &[Lost]) -> Vec<f64> {
        let mut b = vec![0.0; self.size];
        for (p, part) in setup.parts.iter().zip(&self.parts) {
            match part.junction {
                Some(j) => b[j] += p.watts,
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

    /// W/K from every face to the air, for a given temperature rise.
    fn cooling(&self, setup: &Setup, rise: &[f64]) -> Vec<f64> {
        let air = &setup.air;
        let (mut sum, mut all) = (0.0, 0.0);
        for f in self.faces.iter().filter(|f| f.way < EDGE) {
            sum += f.m2 * rise[f.value as usize];
            all += f.m2;
        }
        // The formulas are for the mean over a whole face. Taking them place by place would cool hot
        // spots better than published measurements show.
        let film = films(air, air.ambient_c + sum / all, self.length, self.face_m2, self.girth);
        let one = |f: &Face| {
            let rise = rise[f.value as usize];
            // The surface is a little cooler than the value inside.
            let mut surface = rise;
            let mut each = 0.0;
            for _ in 0..3 {
                let h = film[f.way % CASE] + radiated(air, air.ambient_c + surface);
                each = h / (1.0 + h * f.inner);
                surface = rise / (1.0 + h * f.inner);
            }
            each * f.m2
        };
        self.faces.par_iter().map(one).collect()
    }
}

pub(crate) fn too_hot() -> Failure {
    Failure::Problems(vec![Problem::new(
        "The board cannot shed this much heat. Lower the powers or currents, or add cooling, then run again.",
    )])
}
