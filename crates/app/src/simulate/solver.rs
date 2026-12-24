//! Asking the solver, and taking in its answers.

use ecad_model::NetId;
use ecad_sim::{Aim, Background, Failure, News, Problem, Study};
use gpui::Context;

use crate::{
    simulate::{Answer, ResultKind},
    workspace::{View, Workspace},
};

impl Workspace {
    /// Goes to another kind of result, or comes into the view.
    pub fn simulate(&mut self, what: ResultKind, cx: &mut Context<Self>) {
        self.result_kind = what;
        self.simulation.choose = true;
        self.set_view(View::Simulate, cx);
        self.ask_solver(cx);
        self.paint_results(cx);
        cx.notify();
    }

    /// Takes the results off the board again.
    pub fn leave_results(&mut self, cx: &mut Context<Self>) {
        self.simulation.painting = None;
        self.simulation.shown = None;
        self.update_board(cx, |b| b.painting = None);
    }

    pub(super) fn show_net_results(&mut self, net: NetId, cx: &mut Context<Self>) {
        self.simulation.net = Some(net);
        self.simulation.choose = true;
        self.paint_results(cx);
        cx.notify();
    }

    /// Asks the solver, unless it has already answered this or is working on it.
    pub(super) fn ask_solver(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        let Some(study) = s.study(self.result_kind).filter(|_| self.design.has_board) else {
            if let Some(e) = &s.engine {
                e.0.stop();
            }
            (s.step, s.question) = (None, None);
            s.problems.clear();
            return;
        };
        let known = s
            .answer(self.result_kind)
            .is_some_and(|a| a.results.last && a.setup == s.setup);
        let asked = s.question.as_ref().is_some_and(|(setup, was)| {
            *setup == s.setup && (*was == study || (*was == Study::Both && s.problems.is_empty()))
        });
        if known || asked {
            return;
        }
        s.asked += 1;
        s.question = Some((s.setup.clone(), study));
        s.step = Some("Starting");
        // The test clock allows no other threads, so there a test answers the question itself.
        if cfg!(not(test)) {
            self.send_to_solver(study, cx);
        }
    }

    fn send_to_solver(&mut self, study: Study, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        if s.engine.is_none() {
            let (send, news) = async_channel::unbounded();
            let made = Background::new(move |n, what| {
                // Nobody listens any more once the window is gone.
                let _ = send.try_send((n, what));
            });
            let engine = match made {
                Ok(e) => e,
                Err(e) => {
                    (s.step, s.question) = (None, None);
                    s.asked -= 1;
                    self.flash(format!("The solver could not be started: {e}"), cx);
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
            s.engine = Some((engine, listen));
        }
        if let Some((e, _)) = &s.engine {
            e.ask(&self.design.board, s.setup.clone(), study, Aim::default());
        }
    }

    pub(super) fn hear_from_solver(&mut self, number: u64, news: News, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        // Words from a question that has been replaced since.
        if number != s.asked {
            return;
        }
        let Some((setup, _)) = s.question.clone() else { return };
        match news {
            News::Step(what) => s.step = Some(what),
            News::Answer(results) => {
                s.problems.clear();
                if results.last {
                    (s.step, s.question) = (None, None);
                }
                let answer = |setup| Answer {
                    results: results.clone(),
                    setup,
                };
                if results.power.is_some() {
                    s.power = Some(answer(setup.clone()));
                }
                if results.heat.is_some() {
                    s.heat = Some(answer(setup));
                }
                self.paint_results(cx);
            }
            News::Failed(why) => {
                s.step = None;
                s.problems = match why {
                    Failure::Problems(p) => p,
                    Failure::Stopped => vec![],
                    Failure::NotSolved => vec![Problem {
                        text: "The equations did not settle, so there are no figures. Please report this board.".into(),
                        at: None,
                    }],
                };
                if self.result_kind == ResultKind::Heat {
                    s.heat = None;
                } else {
                    s.power = None;
                }
                self.paint_results(cx);
            }
        }
        cx.notify();
    }
}
