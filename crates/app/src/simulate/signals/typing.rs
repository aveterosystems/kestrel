//! What the user types about a line: its target, how fast it is, and the figures of the calculator.

use ecad_model::mm;
use ecad_sim::Target;
use gpui::Context;

use crate::{
    simulate::{
        Figure,
        figures::{figure, hertz, length},
        signals::Signal,
    },
    workspace::Workspace,
};

/// How far off a line may be while the user has not said.
pub(in crate::simulate) const USUAL_TOLERANCE: f64 = 0.1;

/// The seconds in a figure typed in picoseconds, if a signal can rise in them.
pub(super) fn picoseconds(typed: &str) -> Option<f64> {
    let typed = figure(typed.trim_end_matches("ps")).filter(|v| (1. ..=1e6).contains(v));
    typed.map(|v| v * 1e-12)
}

impl Workspace {
    /// What the user asked of a line.
    pub(in crate::simulate) fn target_of(&self, signal: Signal) -> Option<&Target> {
        self.simulation.setup.signals.target(&self.full_net_name(signal.net))
    }

    /// Changes what a line should have, or takes it away, and keeps it with the rest of the setup.
    pub(in crate::simulate) fn set_target(
        &mut self,
        signal: Signal,
        change: impl FnOnce(Option<Target>) -> Option<Target>,
        cx: &mut Context<Self>,
    ) {
        let net = self.full_net_name(signal.net);
        let new = change(self.target_of(signal).cloned());
        self.change_signals(cx, |s| {
            let targets = &mut s.targets;
            let at = targets.iter().position(|t| t.net == net);
            match (at, new) {
                (Some(i), Some(new)) => targets[i] = Target { net, ..new },
                (None, Some(new)) => targets.push(Target { net, ..new }),
                (Some(i), None) => {
                    targets.remove(i);
                }
                (None, None) => {}
            }
        });
        self.judge_signal();
        // The calculator goes by the target until something is typed in it.
        if self.simulation.lines.calculator.ohms.is_none() {
            self.simulation.fields.remove(&Figure::WidthOhms(signal.net));
        }
        self.ask_for_width(cx);
        self.paint_results(cx);
    }

    /// Takes in a figure typed for the line or for the calculator. False if it cannot be one.
    pub(in crate::simulate) fn signal_figure_typed(
        &mut self,
        what: Figure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let blank = typed.is_empty();
        let ohms = figure(typed.trim_end_matches(['Ω', 'R'])).filter(|v| (1. ..=1000.).contains(v));
        match what {
            Figure::Target(net) if ohms.is_some() || blank => {
                // A box is left by choosing another line, so that one is not to be asked.
                let signal = Signal::of(&self.design.board, net);
                let usual = |ohms| Target {
                    net: String::new(),
                    ohms,
                    tolerance: USUAL_TOLERANCE,
                };
                let change = |t: Option<Target>| {
                    let ohms = ohms?;
                    Some(t.map_or(usual(ohms), |t| Target { ohms, ..t }))
                };
                self.set_target(signal, change, cx);
                true
            }
            Figure::Tolerance(net) => {
                let signal = Signal::of(&self.design.board, net);
                let share = figure(typed.trim_end_matches('%')).filter(|v| (0.1..=100.).contains(v));
                if let Some(share) = share {
                    let tolerance = share / 100.;
                    self.set_target(signal, |t| Some(Target { tolerance, ..t? }), cx);
                }
                share.is_some()
            }
            Figure::Edge(net) => {
                let signal = Signal::of(&self.design.board, net);
                let edge = picoseconds(typed);
                if edge.is_some() || blank {
                    self.set_edge(signal, edge, cx);
                }
                edge.is_some() || blank
            }
            Figure::ProtocolEdge(i) => {
                let edge = picoseconds(typed);
                if let Some(seconds) = edge {
                    self.set_protocol_edge(i, seconds, cx);
                }
                edge.is_some()
            }
            Figure::Hertz => {
                let hertz = hertz(typed);
                if let Some(hertz) = hertz {
                    self.change_signals(cx, |s| s.hertz = hertz);
                }
                hertz.is_some()
            }
            Figure::WidthOhms(_) if ohms.is_some() || blank => {
                self.simulation.lines.calculator.ohms = ohms;
                self.ask_for_width(cx);
                true
            }
            Figure::WidthGap(_) => {
                let gap = length(typed, self.unit()).filter(|g| (mm(0.01)..=mm(5.)).contains(g));
                self.simulation.lines.calculator.gap = gap;
                self.ask_for_width(cx);
                gap.is_some() || blank
            }
            _ => false,
        }
    }

    /// Changes what is asked of the lines and keeps it. Power and heat do not depend on it, so their answers stay.
    pub(in crate::simulate) fn change_signals(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ecad_sim::Signals),
    ) {
        self.change_setup(cx, |s| change(&mut s.setup.signals));
        let simulation = &mut self.simulation;
        for answer in [&mut simulation.power, &mut simulation.heat].into_iter().flatten() {
            answer.setup.signals = simulation.setup.signals.clone();
        }
    }
}
