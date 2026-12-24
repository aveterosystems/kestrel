//! Solving a network, again and again while loads settle.

use super::network::{Network, Warmth};
use crate::control::Control;
use crate::equations::{self, Csr, Multigrid};
use crate::setup::{Demand, Load, Setup};
use crate::{Failure, Problem};

/// Error left in the energy by the equation solver, far below that of the mesh.
const GOAL: f64 = 1e-6;

/// A solved mesh, ready to solve again and again.
pub(crate) struct Ready {
    pub network: Network,
    matrix: Csr<f64>,
    grid: Multigrid,
    /// The drop of every value from its voltage at rest.
    pub x: Vec<f64>,
    /// Watts lost at the last solve, so that a good first guess ends early.
    pub known: f64,
}

impl Ready {
    pub(crate) fn new(network: Network, warm: &Warmth, old: Option<Ready>, control: &Control) -> Result<Self, Failure> {
        control.now("Preparing the equations")?;
        let matrix = network.matrix(warm);
        control.check()?;
        let grid = Multigrid::new(&matrix, control)?;
        let mut x = vec![0.0; network.size];
        let known = old.as_ref().map_or(0.0, |o| o.known);
        if let Some(old) = old {
            network.guess_from(&old.network, &old.x, &mut x);
        }
        Ok(Self {
            network,
            matrix,
            grid,
            x,
            known,
        })
    }

    /// Takes the resistance of the copper at new temperatures. The old multigrid still fits.
    pub(crate) fn warm(&mut self, warm: &Warmth) {
        self.matrix = self.network.matrix(warm);
    }

    /// Solves for one amp between two spots.
    pub(crate) fn solve_one(&mut self, control: &Control) -> Result<(), Failure> {
        let b = self.network.drive(&Setup::default(), &[], &[1.0]);
        equations::solve(&self.matrix, &self.grid, &b, &mut self.x, GOAL, self.known, control).map(|_| ())
    }

    /// Solves for the loads of a setup, repeating while constant-power loads settle. Gives what
    /// each load draws.
    pub(crate) fn solve(&mut self, setup: &Setup, control: &Control) -> Result<Vec<f64>, Failure> {
        control.now("Solving the currents")?;
        let rest = self.network.at_rest(setup);
        let network = &self.network;
        let draws = |x: &[f64]| {
            demand(setup, |i| {
                network.across(&network.loads[i], &rest) + network.across(&network.loads[i], x)
            })
        };
        let mut known = self.known;
        let mut amps = draws(&self.x);
        let changes = setup
            .loads
            .iter()
            .any(|l| matches!(l.draws, Demand::Watts(w) if w > 0.0));
        for _ in 0..60 {
            if let Some(i) = amps.iter().position(|a| !a.is_finite() || *a < 0.0) {
                // The next try must not start from here.
                self.x.fill(0.0);
                return Err(Failure::Problems(vec![too_much(setup, i)]));
            }
            let b = network.drive(setup, &rest, &amps);
            let done = equations::solve(&self.matrix, &self.grid, &b, &mut self.x, GOAL, known, control)?;
            known = known.max(done.energy);
            if !changes {
                return Ok(amps);
            }
            let next = draws(&self.x);
            let moved = next
                .iter()
                .zip(&amps)
                .map(|(a, b)| (a - b).abs() / b.abs().max(1e-12))
                .fold(0.0, f64::max);
            if moved < 1e-6 {
                return Ok(amps);
            }
            amps = next;
        }
        self.x.fill(0.0);
        let i = setup
            .loads
            .iter()
            .position(|l| matches!(l.draws, Demand::Watts(_)))
            .unwrap_or(0);
        Err(Failure::Problems(vec![too_much(setup, i)]))
    }
}

/// What loads draw at given voltages.
fn demand(setup: &Setup, volts: impl Fn(usize) -> f64) -> Vec<f64> {
    let one = |(i, l): (usize, &Load)| match l.draws {
        Demand::Amps(a) => a,
        Demand::Watts(0.0) => 0.0,
        Demand::Watts(w) => w / volts(i),
    };
    setup.loads.iter().enumerate().map(one).collect()
}

fn too_much(setup: &Setup, load: usize) -> Problem {
    Problem::new(format!(
        "{} asks for more power than this copper can deliver. Lower its power, or widen its copper.",
        setup.loads[load].name
    ))
}
