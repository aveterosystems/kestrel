//! What becomes of the results when the board is edited: they go, and what the user said stays.

use gpui::Context;

use crate::{design::Design, simulate::Simulation, workspace::Workspace};

impl Workspace {
    /// Drops every answer, as the board it was about is no longer there. The solver is asked again when someone
    /// looks.
    pub(crate) fn results_are_old(&mut self, cx: &mut Context<Self>) {
        let simulation = &mut self.simulation;
        // Without its engine nothing can be heard of the last question either.
        (simulation.engine, simulation.question, simulation.asked) = (None, None, 0);
        (simulation.step, simulation.power, simulation.heat) = (None, None, None);
        simulation.problems.clear();
        simulation.lines.are_old(&self.design.board);
        simulation.ground.is_old = true;
        simulation.loops.are_old();
        simulation.network.are_old();
        simulation.emitters.are_old();
        if simulation.shown.is_some() || simulation.painting.is_some() {
            self.leave_results(cx);
        }
        self.supplies_follow();
    }

    /// Goes through the loads, parts and nets of the board again, which have other numbers after an edit.
    pub(crate) fn supplies_follow(&mut self) {
        let simulation = &mut self.simulation;
        let design = Design {
            setup: simulation.setup.clone(),
            ..(*self.design).clone()
        };
        let now = Simulation::new(&design);
        if !now.rails.iter().any(|r| Some(r.net) == simulation.net) {
            simulation.net = now.net;
        }
        (simulation.setup, simulation.rails) = (now.setup, now.rails);
        (simulation.warm, simulation.cabled) = (now.warm, now.cabled);
        simulation.measured = now.measured;
        simulation.lines.all = None;
        simulation.fields.clear();
    }
}
