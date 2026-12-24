//! Measuring the resistance between two places.

use std::collections::HashMap;

use super::solver::{Solver, mark};
use super::{Aim, Resistance};
use crate::Failure;
use crate::control::Control;
use crate::power::{self, Job, Network, Ready, Spot, Warmth};
use crate::setup::Setup;

impl Solver {
    /// Ohms from one spot of a net to another, with everything else on the board left open.
    pub fn resistance(
        &mut self,
        setup: &Setup,
        a: &Spot,
        b: &Spot,
        aim: &Aim,
        control: &Control,
    ) -> Result<Resistance, Failure> {
        let setup = Setup {
            sources: vec![],
            loads: vec![],
            necks: vec![],
            ..setup.clone()
        };
        let warm = Warmth {
            level: setup.air.ambient_c,
            map: None,
        };
        let job = Job::Between(a, b);
        let sizes = power::SIZES.times(aim.half());
        let mut splits = HashMap::new();
        let mut old = None;
        let mut before = [f64::MAX; 2];
        loop {
            let network = Network::new(&self.board, &setup, &job, &mut self.copper, &splits, sizes, control)?;
            let mut ready = Ready::new(network, &warm, old.take(), control)?;
            ready.solve_one(control)?;
            let solved = ready.network.results(&self.board, &setup, &ready.x, &[1.0], &warm);
            let ohms = -solved.power.loads[0].volts;
            ready.known = ohms;
            let squares = ready.network.squares();
            let error = solved.power.error;
            let stuck = solved.split.is_empty() || error > 0.7 * before[0];
            before = [before[1], error];
            if error <= aim.error || squares * 2 > aim.squares || stuck {
                return Ok(Resistance { ohms, error, squares });
            }
            mark(&mut splits, solved.split);
            old = Some(ready);
        }
    }
}
