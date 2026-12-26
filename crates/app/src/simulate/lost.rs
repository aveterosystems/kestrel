//! The voltage each supply loses, for comparing versions of a design.

use ecad_model::Board;
use ecad_sim::{Aim, Control, Setup, Solver, Study};

use super::{Answer, ResultKind, Simulation};
use crate::design::Design;

impl Simulation {
    /// What the loads are, if there are any to lose voltage to.
    pub(crate) fn loaded(&self, design: &Design) -> Option<Setup> {
        let is_loaded = design.has_board && self.study(ResultKind::Drop).is_some();
        is_loaded.then(|| self.completed(design))
    }
}

/// The most any part loses on each supply net, in volts. Empty when the setup doesn't fit the board. This can take
/// seconds.
pub(crate) fn lost(board: &Board, setup: Setup) -> Vec<(String, f64)> {
    let mut solver = Solver::new(board);
    let solved = solver.solve(&setup, Study::Power, &Aim::default(), &Control::default(), |_| {});
    let Ok(results) = solved else { return vec![] };
    let mut nets: Vec<String> = setup.sources.iter().map(|s| s.from.net.clone()).collect();
    nets.sort();
    nets.dedup();
    let answer = Answer {
        results,
        setup,
        is_trial: false,
    };
    let one = |net: String| answer.worst(&net).map(|(lost, ..)| (net, lost));
    nets.into_iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn twice_the_current_loses_twice_the_voltage() {
        let design = example::design();
        let setup = Simulation::new(&design).loaded(&design).unwrap();
        let mut doubled = setup.clone();
        for load in &mut doubled.loads {
            let ecad_sim::Demand::Amps(amps) = &mut load.draws else {
                panic!("a load in watts")
            };
            *amps *= 2.;
        }
        let (once, twice) = (lost(&design.board, setup), lost(&design.board, doubled));
        assert!(!once.is_empty());
        for ((net, once), (_, twice)) in once.iter().zip(&twice) {
            assert!(
                *once > 0. && (twice / once - 2.).abs() < 1e-3,
                "{net}: {once} V, {twice} V"
            );
        }
    }

    #[test]
    fn a_design_without_loads_has_nothing_to_lose() {
        let mut design = example::design();
        design.setup.loads.clear();
        assert!(Simulation::new(&design).loaded(&design).is_none());
    }
}
