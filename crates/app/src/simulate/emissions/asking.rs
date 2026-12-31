//! Finding the sources away from the interface thread, working out the area each radiates with, and choosing one.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use async_channel::Sender;
use ecad_model::{NetId, Rect};
use ecad_render::Item as Drawn;
use ecad_sim::{
    Control, Failure, Problem, Setup,
    loops::{Loop, inductance},
    signals::Speed,
};
use gpui::Context;

use super::{
    Answer, Emitter, Emitters, Kind, Of,
    guesses::guess,
    sources::{Seen, fast_nets, size_of, sources},
};
use crate::{
    background::{in_background, on_few_cores},
    design::Design,
    simulate::{ResultKind, signals::Work},
    workspace::{View, Workspace},
};

/// What the work says while it goes on.
enum News {
    Found(Vec<Seen>, Vec<(NetId, Speed)>),
    Answer(usize, Result<Answer, Vec<Problem>>),
}

impl Workspace {
    /// Works out every source, if emissions are on show and this isn't known or on its way.
    pub(crate) fn ask_for_emissions(&mut self, cx: &mut Context<Self>) {
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Emissions;
        if !is_seen || !self.design.has_board {
            return;
        }
        let setup = self.simulation.completed(&self.design);
        let now = Of {
            revision: self.editing.revision,
            schematic: self.design.schematic.clone(),
            copper: setup.copper.clone(),
        };
        if self.simulation.emitters.of.as_ref().is_some_and(|of| of.is(&now)) {
            return;
        }
        let fast = fast_nets(&self.design, &self.simulation.rails, &self.simulation.setup.signals);
        self.simulation.emitters = Emitters {
            chosen: self.simulation.emitters.chosen,
            cursor: self.simulation.emitters.cursor,
            step: Some("Finding the loops"),
            of: Some(now),
            _work: Some(self.start_emissions(setup, fast, cx)),
            found: None,
        };
        cx.notify();
    }

    fn start_emissions(&self, setup: Setup, fast: Vec<(NetId, Speed)>, cx: &mut Context<Self>) -> Work {
        let design = self.design.clone();
        Work::new(|stop| {
            let (send, news) = async_channel::unbounded();
            let solve = move || solve_all(&design, &setup, fast, &stop, &send);
            let made = in_background(solve, cx);
            cx.spawn(async move |this, cx| {
                while let Ok(news) = news.recv().await {
                    if this.update(cx, |this, cx| this.hear_of_emissions(news, cx)).is_err() {
                        return;
                    }
                }
                let is_done = made.await.is_some();
                let _ = this.update(cx, |this, cx| {
                    this.simulation.emitters.step = None;
                    if !is_done {
                        this.flash("Couldn't work out the emissions.", cx);
                    }
                    cx.notify();
                });
            })
        })
    }

    fn hear_of_emissions(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::Found(all, fast) => {
                let made: Vec<Emitter> = all.into_iter().map(|seen| self.emitter(seen, &fast)).collect();
                let emitters = &mut self.simulation.emitters;
                emitters.chosen = emitters.chosen.min(made.len().saturating_sub(1));
                emitters.step = Some("Following the current");
                emitters.found = Some(made);
            }
            News::Answer(which, answer) => {
                let emitters = &mut self.simulation.emitters;
                if let Some(found) = emitters.found.as_mut().and_then(|all| all.get_mut(which)) {
                    found.answer = Some(answer);
                }
                self.emissions_follow_figures();
                if which == self.simulation.emitters.chosen {
                    self.paint_results(cx);
                }
            }
        }
        cx.notify();
    }

    /// A source with the parts it rings, its size and its guessed current.
    fn emitter(&self, seen: Seen, fast: &[(NetId, Speed)]) -> Emitter {
        let parts = seen.parts;
        let board = &self.design.board;
        let size = size_of(board, &parts);
        let speed = fast
            .iter()
            .find(|(net, _)| seen.kind == Kind::Signal(*net))
            .map(|(_, speed)| speed);
        let known = (board, &self.simulation.setup, &self.simulation.rails[..]);
        let (guess, from) = guess(known, seen.kind, &parts, speed);
        Emitter {
            of: seen.of,
            name: seen.name,
            kind: seen.kind,
            asked: seen.asked,
            parts,
            size,
            guess,
            from,
            answer: None,
            spectrum: None,
        }
    }

    /// Shows one of the sources, in the panel and on the board.
    pub(in crate::simulate) fn show_emitter(&mut self, which: usize, cx: &mut Context<Self>) {
        self.simulation.emitters.chosen = which;
        self.simulation.choose = true;
        // Its figures are in the same boxes as the last one's.
        self.emitter_fields_are_old();
        self.paint_results(cx);
        let parts = self
            .simulation
            .emitters
            .chosen()
            .map(|e| e.parts.clone())
            .unwrap_or_default();
        let boxes = parts
            .iter()
            .map(|p| Drawn::Footprint(*p as u32).bounds(&self.design.board));
        if let Some(area) = boxes.reduce(Rect::union) {
            self.reveal_on_board(area, cx);
        }
        cx.notify();
    }

    /// A click on a part shows the first source it is in.
    pub(in crate::simulate) fn emissions_click(&mut self, part: Option<usize>, cx: &mut Context<Self>) {
        let all = self.simulation.emitters.found.iter().flatten();
        let which = all
            .enumerate()
            .find(|(_, e)| part.is_some_and(|p| e.parts.contains(&p)))
            .map(|(i, _)| i);
        if let Some(which) = which.filter(|w| *w != self.simulation.emitters.chosen) {
            self.show_emitter(which, cx);
        }
    }
}

impl Of {
    fn is(&self, other: &Self) -> bool {
        let same_design = self.revision == other.revision && Arc::ptr_eq(&self.schematic, &other.schematic);
        same_design && self.copper == other.copper
    }
}

/// Finds the sources and works out one loop after the other. Nobody listens any more once the board was edited.
fn solve_all(design: &Design, setup: &Setup, fast: Vec<(NetId, Speed)>, stop: &AtomicBool, send: &Sender<News>) {
    let board = &design.board;
    let nets: Vec<NetId> = fast.iter().map(|(net, _)| *net).collect();
    let all = sources(design, &nets);
    let loops: Vec<(usize, Loop)> = all
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s.asked.clone()?)))
        .collect();
    let _ = send.try_send(News::Found(all, fast));
    let control = Control {
        stop: Some(stop),
        progress: None,
    };
    for (which, asked) in loops {
        let start = Instant::now();
        let answer = match on_few_cores(|| inductance(board, setup, &asked, &control)) {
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
