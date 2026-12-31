//! Working out the loads of the supply on show away from the interface thread, one after the other, and choosing one.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use async_channel::Sender;
use ecad_model::NetId;
use ecad_needs::{Decoupling, decoupling};
use ecad_sim::{Control, Failure, Problem, Setup, decoupling::impedance};
use gpui::Context;

use super::{Answer, Found, Networks, Of};
use crate::{
    background::{in_background, on_few_cores},
    design::Design,
    simulate::{ResultKind, signals::Work},
    workspace::{View, Workspace},
};

/// Parts that take power but have no decoupling of their own.
const NOT_LOADS: &[&str] = &["C", "R", "L", "FB", "D", "LED", "TP", "J", "P", "CN", "F", "SW", "JP"];

/// What the work says while it goes on.
enum News {
    Found(Vec<Decoupling>),
    Answer(usize, Result<Answer, Vec<Problem>>),
}

impl Workspace {
    /// Works out every load of the supply on show, if it is on show and this isn't known or on its way.
    pub(crate) fn ask_for_network(&mut self, cx: &mut Context<Self>) {
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Network;
        let Some(net) = self.simulation.net.filter(|_| is_seen && self.design.has_board) else {
            return;
        };
        let setup = self.simulation.completed(&self.design);
        let now = Of {
            revision: self.editing.revision,
            net,
            copper: setup.copper.clone(),
        };
        if self.simulation.network.of.as_ref().is_some_and(|of| of.is(&now)) {
            return;
        }
        let chosen = match &self.simulation.network.of {
            Some(of) if of.net == net => self.simulation.network.chosen,
            _ => 0,
        };
        self.simulation.network = Networks {
            chosen,
            step: Some("Finding the capacitors"),
            of: Some(now),
            _work: Some(self.start_network(net, setup, cx)),
            ..Networks::default()
        };
        cx.notify();
    }

    fn start_network(&self, net: NetId, setup: Setup, cx: &mut Context<Self>) -> Work {
        let design = self.design.clone();
        let rail = self.simulation.rails.iter().find(|r| r.net == net).cloned();
        let (loads, source) = rail.map_or((vec![], None), |r| (r.loads, r.source));
        let regulator = self.ripple_of(net).regulator();
        Work::new(|stop| {
            let (send, news) = async_channel::unbounded();
            let solve = move || solve_all(&design, &setup, net, (&loads, source, regulator), &stop, &send);
            let made = in_background(solve, cx);
            cx.spawn(async move |this, cx| {
                while let Ok(news) = news.recv().await {
                    if this.update(cx, |this, cx| this.hear_of_network(news, cx)).is_err() {
                        return;
                    }
                }
                let is_done = made.await.is_some();
                let _ = this.update(cx, |this, cx| {
                    this.simulation.network.step = None;
                    if !is_done {
                        this.flash("Couldn't work out the decoupling.", cx);
                    }
                    cx.notify();
                });
            })
        })
    }

    fn hear_of_network(&mut self, news: News, cx: &mut Context<Self>) {
        let networks = &mut self.simulation.network;
        match news {
            News::Found(all) => {
                let new = |decoupling| Found {
                    decoupling,
                    answer: None,
                };
                networks.chosen = networks.chosen.min(all.len().saturating_sub(1));
                networks.step = Some("Following the current");
                networks.found = Some(all.into_iter().map(new).collect());
            }
            News::Answer(which, answer) => {
                if let Some(found) = networks.found.as_mut().and_then(|all| all.get_mut(which)) {
                    found.answer = Some(answer);
                }
            }
        }
        cx.notify();
    }

    /// Shows one of the loads, in the panel and on the board.
    pub(in crate::simulate) fn show_network_load(&mut self, which: usize, cx: &mut Context<Self>) {
        self.simulation.network.chosen = which;
        if let Some(found) = self.simulation.network.chosen() {
            let part = found.part();
            self.show_part(part, cx);
        }
        cx.notify();
    }

    /// A click on a load shows it.
    pub(in crate::simulate) fn network_click(&mut self, part: Option<usize>, cx: &mut Context<Self>) {
        let all = self.simulation.network.found.iter().flatten();
        let which = all
            .enumerate()
            .find(|(_, found)| Some(found.part()) == part)
            .map(|(i, _)| i);
        if let Some(which) = which {
            self.show_network_load(which, cx);
        }
    }

    /// Works out the curves again for other figures of the regulator, on the copper already found.
    pub(in crate::simulate) fn network_follows_figures(&mut self, cx: &mut Context<Self>) {
        let Some(net) = self.simulation.net else { return };
        let regulator = self.ripple_of(net).regulator();
        for found in self.simulation.network.found.iter_mut().flatten() {
            let network = &mut found.decoupling.network;
            [network.regulator.ohms, network.regulator.henries] = regulator;
            if let Some(Ok(answer)) = &mut found.answer {
                answer.result = Arc::new(answer.result.again(network));
            }
        }
        cx.notify();
    }
}

impl Of {
    fn is(&self, other: &Self) -> bool {
        self.revision == other.revision && self.net == other.net && self.copper == other.copper
    }
}

/// Finds the loads of a supply and works out one after the other. Nobody listens any more once the board was edited.
fn solve_all(
    design: &Design,
    setup: &Setup,
    net: NetId,
    (loads, source, regulator): (&[usize], Option<usize>, [f64; 2]),
    stop: &AtomicBool,
    send: &Sender<News>,
) {
    let board = &design.board;
    let all: Vec<Decoupling> = loads
        .iter()
        .filter(|part| is_decoupled_load(board, **part))
        .filter_map(|&load| decoupling(board, net, load, source, regulator))
        .collect();
    let _ = send.try_send(News::Found(all.clone()));
    let control = Control {
        stop: Some(stop),
        progress: None,
    };
    for (which, found) in all.iter().enumerate() {
        let start = Instant::now();
        let answer = match on_few_cores(|| impedance(board, setup, &found.network, &control)) {
            Ok(result) => Ok(Answer {
                result: Arc::new(result),
                seconds: start.elapsed().as_secs_f64(),
            }),
            Err(Failure::Stopped) => return,
            Err(Failure::Problems(problems)) => Err(problems),
            Err(Failure::NotSolved) => Err(vec![Problem {
                text: "The solver didn't converge. Please report this board.".into(),
                at: None,
            }]),
        };
        let _ = send.try_send(News::Answer(which, answer));
    }
}

/// Whether a part that takes power from a supply has decoupling of its own: chips do, resistors and connectors don't.
pub(crate) fn is_decoupled_load(board: &ecad_model::Board, part: usize) -> bool {
    let reference = board.footprints.get(part).map_or("", |f| f.reference());
    !NOT_LOADS.contains(&reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic()))
}
