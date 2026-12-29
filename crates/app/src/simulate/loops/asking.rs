//! Working out the loops away from the interface thread, and choosing one.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use async_channel::Sender;
use ecad_model::Rect;
use ecad_render::Item as Drawn;
use ecad_sim::{
    Control, Failure, Problem, Setup,
    loops::{Loop, inductance},
};
use gpui::Context;

use super::{Answer, Found, Loops, Of, loop_name, loops_of};
use crate::{
    background::{in_background, on_few_cores},
    design::Design,
    simulate::{ResultKind, signals::Work},
    workspace::{View, Workspace},
};

/// What the work says while it goes on.
enum News {
    Found(Vec<Loop>),
    Answer(usize, Result<Answer, Vec<Problem>>),
}

impl Workspace {
    /// Works out every loop, if they are on show and this isn't known or on its way.
    pub(crate) fn ask_for_loops(&mut self, cx: &mut Context<Self>) {
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Loops;
        if !is_seen || !self.design.has_board {
            return;
        }
        let setup = self.simulation.completed(&self.design);
        let now = Of {
            revision: self.editing.revision,
            schematic: self.design.schematic.clone(),
            copper: setup.copper.clone(),
        };
        if self.simulation.loops.of.as_ref().is_some_and(|of| of.is(&now)) {
            return;
        }
        self.simulation.loops = Loops {
            chosen: self.simulation.loops.chosen,
            step: Some("Finding the loops"),
            of: Some(now),
            _work: Some(self.start_loops(setup, cx)),
            found: None,
        };
        cx.notify();
    }

    fn start_loops(&self, setup: Setup, cx: &mut Context<Self>) -> Work {
        let design = self.design.clone();
        Work::new(|stop| {
            let (send, news) = async_channel::unbounded();
            let made = in_background(move || solve_all(&design, &setup, &stop, &send), cx);
            cx.spawn(async move |this, cx| {
                while let Ok(news) = news.recv().await {
                    if this.update(cx, |this, cx| this.hear_of_loops(news, cx)).is_err() {
                        return;
                    }
                }
                let is_done = made.await.is_some();
                let _ = this.update(cx, |this, cx| {
                    this.simulation.loops.step = None;
                    if !is_done {
                        this.flash("Couldn't work out the switching loops.", cx);
                    }
                    cx.notify();
                });
            })
        })
    }

    fn hear_of_loops(&mut self, news: News, cx: &mut Context<Self>) {
        let board = &self.design.board;
        let loops = &mut self.simulation.loops;
        match news {
            News::Found(all) => {
                let new = |asked: Loop| Found {
                    name: loop_name(board, &asked),
                    asked,
                    answer: None,
                };
                loops.chosen = loops.chosen.min(all.len().saturating_sub(1));
                loops.step = Some("Following the current");
                loops.found = Some(all.into_iter().map(new).collect());
            }
            News::Answer(which, answer) => {
                if let Some(found) = loops.found.as_mut().and_then(|all| all.get_mut(which)) {
                    found.answer = Some(answer);
                }
                if which == loops.chosen {
                    self.paint_results(cx);
                }
            }
        }
        cx.notify();
    }

    /// Shows one of the loops, in the panel and on the board.
    pub(in crate::simulate) fn show_loop(&mut self, which: usize, cx: &mut Context<Self>) {
        self.simulation.loops.chosen = which;
        self.simulation.choose = true;
        self.paint_results(cx);
        self.go_to_loop(cx);
    }

    pub(in crate::simulate) fn go_to_loop(&mut self, cx: &mut Context<Self>) {
        let Some(found) = self.simulation.loops.chosen() else {
            return;
        };
        let passed = found.asked.switches.iter().chain(&found.asked.capacitors);
        let boxes = passed.map(|p| Drawn::Footprint(p.part as u32).bounds(&self.design.board));
        let area = boxes.reduce(Rect::union);
        if let Some(area) = area {
            self.reveal_on_board(area, cx);
        }
        cx.notify();
    }

    /// A click on a part goes to its loop.
    pub(in crate::simulate) fn loops_click(&mut self, part: Option<usize>, cx: &mut Context<Self>) {
        let all = self.simulation.loops.found.iter().flatten();
        let holds = |found: &Found| {
            let mut passed = found.asked.switches.iter().chain(&found.asked.capacitors);
            passed.any(|p| Some(p.part) == part)
        };
        let which = all.enumerate().find(|(_, found)| holds(found)).map(|(i, _)| i);
        if let Some(which) = which.filter(|w| *w != self.simulation.loops.chosen) {
            self.show_loop(which, cx);
        }
    }
}

impl Of {
    fn is(&self, other: &Self) -> bool {
        let same_design = self.revision == other.revision && Arc::ptr_eq(&self.schematic, &other.schematic);
        same_design && self.copper == other.copper
    }
}

/// Finds the loops and works out one after the other. Nobody listens any more once the board was edited.
fn solve_all(design: &Design, setup: &Setup, stop: &AtomicBool, send: &Sender<News>) {
    let all = loops_of(&design.board, &design.schematic);
    let _ = send.try_send(News::Found(all.clone()));
    let control = Control {
        stop: Some(stop),
        progress: None,
    };
    for (which, asked) in all.iter().enumerate() {
        let start = Instant::now();
        let answer = match on_few_cores(|| inductance(&design.board, setup, asked, &control)) {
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
