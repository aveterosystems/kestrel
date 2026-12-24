//! Choosing a line, starting the work on it and taking in what comes back.

use std::{collections::HashSet, sync::Arc};

use ecad_model::{NetId, Point, mm};
use ecad_render::Item as Drawn;
use ecad_sim::{
    Control, Failure, Problem, Target, USUAL_EDGE,
    impedance::{Piece, Return},
};
use gpui::{AppContext, Context};

use crate::{
    drawings::{DrawingId, pointer::UnderPointer},
    simulate::{
        Figure, ResultKind,
        figures::{figure, hertz, length, show},
        signals::{
            Calculator, Followed, Judged, Look, Signal, Work,
            follow::{follow, look},
            judge::{judge, ohms},
            signal_of, signals,
        },
    },
    workspace::{Selection, View, Workspace},
};

/// How far off a line may be while the user has not said.
pub(in crate::simulate) const USUAL_TOLERANCE: f64 = 0.1;

impl Workspace {
    /// Takes the net that is selected along into the view.
    pub(crate) fn look_at_selected_net(&mut self) {
        if let Some(net) = self.selected_net() {
            let signal = signal_of(&self.design, net);
            if self.all_signals().contains(&signal) {
                self.simulation.lines.choose(signal);
            }
        }
    }

    pub(in crate::simulate) fn all_signals(&mut self) -> &[Signal] {
        let simulation = &mut self.simulation;
        let supplies = || -> HashSet<NetId> { simulation.rails.iter().map(|r| r.net).collect() };
        simulation
            .lines
            .all
            .get_or_insert_with(|| signals(&self.design, &supplies()))
    }

    /// Shows the line that was looked at last, or the first one worth a look.
    pub(in crate::simulate) fn open_signals(&mut self, cx: &mut Context<Self>) {
        if !self.design.has_board {
            return;
        }
        self.look_at_selected_net();
        if self.simulation.lines.chosen.is_none() {
            let all = self.all_signals().to_vec();
            let wanted = |s: &&Signal| self.target_of(**s).is_some();
            if let Some(first) = all.iter().find(wanted).or(all.first()) {
                self.simulation.lines.choose(*first);
            }
        }
        if let Some(signal) = self.simulation.lines.chosen {
            self.select(Selection::Net(signal.net), false, cx);
        }
        self.ask_about_signal(cx);
    }

    /// Whatever net is selected while signals are on show is the one to look at.
    pub(crate) fn net_selected_in_signals(&mut self, cx: &mut Context<Self>) {
        let Selection::Net(net) = self.selection else { return };
        if self.view != View::Simulate || self.result_kind != ResultKind::Signals {
            return;
        }
        let signal = signal_of(&self.design, net);
        if self.simulation.lines.chosen != Some(signal) {
            self.simulation.lines.choose(signal);
            self.simulation
                .fields
                .retain(|f, _| !matches!(f, Figure::WidthOhms(_) | Figure::WidthGap(_)));
            self.simulation.choose = true;
            self.paint_results(cx);
        }
        self.ask_about_signal(cx);
    }

    /// A click on the board goes to another line, or cuts across this one there.
    pub(in crate::simulate) fn signals_click(&mut self, thing: Option<Drawn>, cx: &mut Context<Self>) {
        let Some(net) = thing.map(|t| t.net(&self.design.board)).filter(|n| *n != NetId::NONE) else {
            return;
        };
        let spot = self.pointer.spot.map(|(_, at)| at);
        self.simulation.lines.clicked = spot;
        if self.simulation.lines.chosen.is_some_and(|s| s.nets().any(|n| n == net)) {
            if let Some((net, piece)) = spot.and_then(|at| self.piece_near(at)) {
                self.look_closely(net, piece, cx);
            }
            return;
        }
        self.pointer.clicked = spot.map(|at| (DrawingId::Board, at));
        self.select(Selection::Net(net), false, cx);
    }

    /// The impedance under the pointer.
    pub(in crate::simulate) fn signal_note(&self, at: Point) -> Option<UnderPointer> {
        let pair = self.simulation.lines.chosen?.partner.is_some();
        let (_, piece) = self.piece_near(at)?;
        if from_line(at, piece.from, piece.to) > piece.width as f64 {
            return None;
        }
        let width = self.unit().full(piece.width as f64, 3);
        let name = match (ohms(&piece, pair), piece.path) {
            (_, Return::Missing) => "No return path".to_owned(),
            (_, Return::Inside) => "Inside its own copper".to_owned(),
            (Some(z), _) => show(ResultKind::Signals, z),
            (None, _) => "Not beside its partner".to_owned(),
        };
        Some(UnderPointer {
            name,
            about: format!("On {}, {width} wide", self.design.layer_name(piece.layer)),
        })
    }

    /// The piece of the line that is nearest to a place, on the layer that is worked on if it is there as well.
    fn piece_near(&self, at: Point) -> Option<(NetId, Piece)> {
        let found = self.simulation.lines.found.as_ref()?;
        let active = self.design.facts.copper.get(self.board_shows.layer);
        let all = found.along.iter().flat_map(|(n, a)| a.pieces.iter().map(|p| (*n, *p)));
        all.min_by_key(|(_, p)| {
            let off = (from_line(at, p.from, p.to) - p.width as f64 / 2.).max(0.);
            (off as i64, Some(&p.layer) != active)
        })
    }

    /// Follows the chosen line, unless that is done or under way.
    pub(in crate::simulate) fn ask_about_signal(&mut self, cx: &mut Context<Self>) {
        let lines = &mut self.simulation.lines;
        let Some(signal) = lines.chosen.filter(|_| self.design.has_board) else {
            return;
        };
        if lines.found.is_some() || lines.following.is_some() || !lines.problems.is_empty() {
            return;
        }
        lines.step = Some("Starting");
        let (bench, design) = (lines.bench.clone(), self.design.clone());
        lines.following = Some(Work::new(|stop| {
            let (send, steps) = async_channel::unbounded();
            let made = cx.background_spawn(async move {
                let progress = move |step| {
                    // Nobody listens any more once another line was chosen.
                    let _ = send.try_send(step);
                };
                let control = Control {
                    stop: Some(&stop),
                    progress: Some(&progress),
                };
                follow(&design.board, signal, &bench, &control)
            });
            cx.spawn(async move |this, cx| {
                while let Ok(step) = steps.recv().await {
                    let _ = this.update(cx, |this, cx| {
                        this.simulation.lines.step = Some(step);
                        cx.notify();
                    });
                }
                let made = made.await;
                let _ = this.update(cx, |this, cx| this.signal_followed(made, cx));
            })
        }));
        cx.notify();
    }

    fn signal_followed(&mut self, made: Result<Followed, Failure>, cx: &mut Context<Self>) {
        let lines = &mut self.simulation.lines;
        (lines.following, lines.step) = (None, None);
        match made {
            Ok(found) => {
                lines.found = Some(Arc::new(found));
                self.judge_signal();
                let clicked = self.simulation.lines.clicked.take();
                let first = clicked.and_then(|at| self.piece_near(at)).or_else(|| {
                    let found = self.simulation.lines.found.as_ref()?;
                    Some((found.signal.net, found.typical(self.simulation.lines.judged.usual)?))
                });
                if let Some((net, piece)) = first {
                    self.look_closely(net, piece, cx);
                }
            }
            Err(Failure::Stopped) => {}
            Err(Failure::Problems(problems)) => lines.problems = problems,
            Err(Failure::NotSolved) => {
                lines.problems = vec![Problem {
                    text: "This line could not be worked out. Please report this board.".into(),
                    at: None,
                }];
            }
        }
        self.paint_results(cx);
        cx.notify();
    }

    /// Cuts across the line at one place.
    pub(in crate::simulate) fn look_closely(&mut self, net: NetId, piece: Piece, cx: &mut Context<Self>) {
        let lines = &mut self.simulation.lines;
        let Some(signal) = lines.chosen else { return };
        let (bench, design) = (lines.bench.clone(), self.design.clone());
        lines.looking = Some(Work::new(|_| {
            let made = cx.background_spawn(async move { look(&design.board, signal, net, piece, &bench) });
            cx.spawn(async move |this, cx| {
                let made: Result<Look, Failure> = made.await;
                let _ = this.update(cx, |this, cx| {
                    this.simulation.lines.looking = None;
                    this.simulation.lines.look = made.ok();
                    this.ask_for_width(cx);
                    cx.notify();
                });
            })
        }));
        cx.notify();
    }

    /// Holds the figures against the target again.
    fn judge_signal(&mut self) {
        let Some(found) = self.simulation.lines.found.clone() else {
            return;
        };
        let target = self.target_of(found.signal);
        let judged = judge(&found.along, target, |piece| found.delay(piece));
        let verdict = target.map(|t| (judged.usual, t.ohms, judged.passes(t)));
        let lines = &mut self.simulation.lines;
        lines.judged = judged;
        match verdict {
            Some(v) => lines.verdicts.insert(found.signal, v),
            None => lines.verdicts.remove(&found.signal),
        };
    }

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
                let signal = signal_of(&self.design, net);
                let usual = |ohms| Target {
                    net: String::new(),
                    ohms,
                    tolerance: USUAL_TOLERANCE,
                    edge: USUAL_EDGE,
                };
                let change = |t: Option<Target>| {
                    let ohms = ohms?;
                    Some(t.map_or(usual(ohms), |t| Target { ohms, ..t }))
                };
                self.set_target(signal, change, cx);
                true
            }
            Figure::Tolerance(net) => {
                let signal = signal_of(&self.design, net);
                let share = figure(typed.trim_end_matches('%')).filter(|v| (0.1..=100.).contains(v));
                if let Some(share) = share {
                    let tolerance = share / 100.;
                    self.set_target(signal, |t| Some(Target { tolerance, ..t? }), cx);
                }
                share.is_some()
            }
            Figure::Edge(net) => {
                let signal = signal_of(&self.design, net);
                let edge = figure(typed.trim_end_matches("ps")).filter(|v| (1. ..=1e6).contains(v));
                if let Some(edge) = edge {
                    self.set_target(
                        signal,
                        |t| {
                            Some(Target {
                                edge: edge * 1e-12,
                                ..t?
                            })
                        },
                        cx,
                    );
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

impl super::Lines {
    /// Goes to another line. What was known of the last one goes, but not what the solver has learnt.
    fn choose(&mut self, signal: Signal) {
        if self.chosen == Some(signal) {
            return;
        }
        self.chosen = Some(signal);
        (self.following, self.looking, self.step) = (None, None, None);
        (self.found, self.look, self.judged) = (None, None, Judged::default());
        self.problems.clear();
        // What was chosen for the last line does not fit this one.
        self.calculator = Calculator::default();
    }

    /// Stops what is under way, as something else is on show.
    pub(in crate::simulate) fn rest(&mut self) {
        (self.following, self.step) = (None, None);
    }
}

/// How far a place is from a straight line between two others, in nanometres.
pub(super) fn from_line(at: Point, from: Point, to: Point) -> f64 {
    let along = [(to.x - from.x) as f64, (to.y - from.y) as f64];
    let off = [(at.x - from.x) as f64, (at.y - from.y) as f64];
    let long = along[0].powi(2) + along[1].powi(2);
    let share = if long > 0. {
        ((along[0] * off[0] + along[1] * off[1]) / long).clamp(0., 1.)
    } else {
        0.
    };
    (off[0] - along[0] * share).hypot(off[1] - along[1] * share)
}
