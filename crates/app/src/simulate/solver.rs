//! Asking the solver, and taking in its answers.

use ecad_model::NetId;
use ecad_sim::{Aim, Background, Failure, News, Problem, Setup, Study};
use gpui::Context;

use crate::{
    simulate::{Answer, ResultKind},
    workspace::{View, Workspace},
};

impl Workspace {
    /// Goes to another kind of result, or comes into the view.
    pub(crate) fn simulate(&mut self, what: ResultKind, cx: &mut Context<Self>) {
        self.result_kind = what;
        self.simulation.choose = true;
        self.set_view(View::Simulate, cx);
        if what == ResultKind::Signals {
            self.open_signals(cx);
        } else {
            self.simulation.lines.rest();
        }
        if what == ResultKind::Ground {
            self.bring_up_ground(cx);
        }
        self.ask_solver(cx);
        self.paint_results(cx);
        cx.notify();
    }

    /// Takes the results off the board again.
    pub(crate) fn leave_results(&mut self, cx: &mut Context<Self>) {
        self.simulation.painting = None;
        self.simulation.shown = None;
        self.paint_board(None, cx);
    }

    pub(super) fn show_net_results(&mut self, net: NetId, cx: &mut Context<Self>) {
        self.simulation.net = Some(net);
        self.simulation.choose = true;
        self.ask_solver(cx);
        self.paint_results(cx);
        cx.notify();
    }

    /// Asks the solver, unless it has already answered this or is working on it.
    pub(super) fn ask_solver(&mut self, cx: &mut Context<Self>) {
        self.ask_for_loops(cx);
        self.ask_for_network(cx);
        self.ask_for_emissions(cx);
        let simulation = &mut self.simulation;
        let question = simulation.question_about(self.result_kind, &self.design);
        let Some((setup, study)) = question.filter(|_| self.design.has_board) else {
            if let Some(e) = &simulation.engine {
                e.0.stop();
            }
            (simulation.step, simulation.question) = (None, None);
            simulation.problems.clear();
            return;
        };
        let known = simulation
            .answer(self.result_kind)
            .is_some_and(|a| a.results.last && a.setup == setup);
        let asked = simulation.question.as_ref().is_some_and(|(asked, was)| {
            *asked == setup && (*was == study || (*was == Study::Both && simulation.problems.is_empty()))
        });
        if known || asked {
            return;
        }
        simulation.asked += 1;
        simulation.question = Some((setup.clone(), study));
        simulation.step = Some("Starting");
        // The test clock allows no other threads, so there a test answers the question itself, but for a trial by hand.
        if cfg!(not(test)) || std::env::var_os("TRY_STEPS").is_some() {
            self.send_to_solver(setup, study, cx);
        }
    }

    fn send_to_solver(&mut self, setup: Setup, study: Study, cx: &mut Context<Self>) {
        let simulation = &mut self.simulation;
        if simulation.engine.is_none() {
            let (send, news) = async_channel::unbounded();
            let made = Background::new(move |n, what| {
                // Nobody listens any more once the window is gone.
                let _ = send.try_send((n, what));
            });
            let engine = match made {
                Ok(e) => e,
                Err(e) => {
                    (simulation.step, simulation.question) = (None, None);
                    simulation.asked -= 1;
                    self.flash(format!("Couldn't start the solver: {e}"), cx);
                    return;
                }
            };
            let listen = cx.spawn(async move |this, cx| {
                while let Ok((n, what)) = news.recv().await {
                    if this.update(cx, |this, cx| this.hear_from_solver(n, what, cx)).is_err() {
                        return;
                    }
                }
            });
            simulation.engine = Some((engine, listen));
        }
        if let Some((e, _)) = &simulation.engine {
            e.ask(&self.design.board, setup, study, Aim::default());
        }
    }

    pub(super) fn hear_from_solver(&mut self, number: u64, news: News, cx: &mut Context<Self>) {
        let simulation = &mut self.simulation;
        // Words from a question that has been replaced since.
        if number != simulation.asked {
            return;
        }
        let Some((setup, _)) = simulation.question.clone() else {
            return;
        };
        match news {
            News::Step(what) => simulation.step = Some(what),
            News::Answer(results) => {
                simulation.problems.clear();
                if results.last {
                    (simulation.step, simulation.question) = (None, None);
                }
                // A setup that the user completes is asked about at once, so this is about the one there is.
                let is_trial = simulation.study(self.result_kind).is_none();
                let answer = |setup| Answer {
                    results: results.clone(),
                    setup,
                    is_trial,
                };
                if results.power.is_some() {
                    simulation.power = Some(answer(setup.clone()));
                }
                if results.heat.is_some() {
                    simulation.heat = Some(answer(setup));
                }
                self.paint_results(cx);
            }
            News::Failed(why) => {
                simulation.step = None;
                simulation.problems = match why {
                    Failure::Problems(p) => p,
                    Failure::Stopped => vec![],
                    Failure::NotSolved => vec![Problem {
                        text: "The solver didn't converge. Please report this board.".into(),
                        at: None,
                    }],
                };
                if self.result_kind == ResultKind::Heat {
                    simulation.heat = None;
                } else {
                    simulation.power = None;
                }
                self.paint_results(cx);
            }
        }
        cx.notify();
    }
}
