//! The review of the whole board: what each signal loses where it changes layer, the fastest signals first.

use std::collections::HashMap;

use ecad_model::Point;
use ecad_sim::{
    Problem,
    signals::{Edge, LayerChange, Review, Signal, Unknown},
};
use gpui::{AppContext, Context};

use crate::{
    simulate::signals::{Scope, Work},
    workspace::Workspace,
};

/// What is known of the layer changes on the board.
#[derive(Default)]
pub(in crate::simulate) struct Reviewed {
    /// By signal, with the edge they were worked out for.
    changes: HashMap<Signal, (Edge, Vec<LayerChange>)>,
    /// Those that cost a signal something, the worst first.
    pub(in crate::simulate) worst: Vec<(Signal, LayerChange)>,
    /// Why nothing can be said of some, how many those are, and where one of them is.
    pub(in crate::simulate) unknown: Vec<(Unknown, usize, Signal, Point)>,
    /// How many signals are still to be worked out.
    pub(in crate::simulate) left: usize,
    pub(in crate::simulate) problems: Vec<Problem>,
    /// The place that the user went to last.
    pub(in crate::simulate) shown: Option<Point>,
    work: Option<Work>,
}

impl Reviewed {
    /// How many layer changes were looked at.
    pub(in crate::simulate) fn count(&self) -> usize {
        self.changes.values().map(|c| c.1.len()).sum()
    }

    /// How many of them nothing can be said of.
    pub(in crate::simulate) fn count_unknown(&self) -> usize {
        self.unknown.iter().map(|u| u.1).sum()
    }

    pub(in crate::simulate) fn is_done(&self) -> bool {
        self.left == 0 && self.problems.is_empty() && !self.changes.is_empty()
    }

    /// The layer changes of one signal, if they were worked out.
    pub(in crate::simulate) fn of(&self, signal: Signal) -> Option<&[LayerChange]> {
        self.changes.get(&signal).map(|c| &*c.1)
    }

    fn sort(&mut self) {
        let all = self
            .changes
            .iter()
            .flat_map(|(signal, (_, all))| all.iter().map(|c| (*signal, c)));
        self.worst.clear();
        self.unknown.clear();
        for (signal, change) in all {
            match change.lost {
                Ok(lost) if lost.stands_out() => self.worst.push((signal, change.clone())),
                Ok(_) => {}
                Err(why) => match self.unknown.iter_mut().find(|u| u.0 == why) {
                    Some(same) => same.1 += 1,
                    None => self.unknown.push((why, 1, signal, change.at)),
                },
            }
        }
        let most = |c: &LayerChange| c.lost.map_or(0., |l| l.most);
        // By place where they are alike, so that the list does not change its order while it grows.
        let place = |c: &LayerChange| (c.at.x, c.at.y);
        self.worst
            .sort_by(|(_, a), (_, b)| most(b).total_cmp(&most(a)).then(place(a).cmp(&place(b))));
        self.unknown.sort_by_key(|u| (std::cmp::Reverse(u.1), u.3.x, u.3.y));
    }
}

impl Workspace {
    /// Works out the signals that are new, or that have another edge than before.
    pub(super) fn ask_for_review(&mut self, cx: &mut Context<Self>) {
        let all = self.all_signals().to_vec();
        let edge = |s: &Signal| Some((*s, self.speed_of(*s)?.edge()?));
        let mut wanted: Vec<(Signal, Edge)> = all.iter().filter_map(edge).collect();
        let reviewed = &mut self.simulation.lines.review;
        if !reviewed.problems.is_empty() {
            return;
        }
        reviewed.changes.retain(|s, (edge, _)| wanted.contains(&(*s, *edge)));
        wanted.retain(|(s, _)| !reviewed.changes.contains_key(s));
        wanted.sort_by(|a, b| a.1.rise.total_cmp(&b.1.rise));
        reviewed.left = wanted.len();
        reviewed.sort();
        let work = (!wanted.is_empty()).then(|| self.start_review(wanted, cx));
        self.simulation.lines.review.work = work;
        cx.notify();
    }

    fn start_review(&self, wanted: Vec<(Signal, Edge)>, cx: &mut Context<Self>) -> Work {
        let design = self.design.clone();
        Work::new(|stop| {
            let (send, found) = async_channel::unbounded();
            let made = cx.background_spawn(async move {
                let review = Review::new(&design.board)?;
                review.every(&wanted, &stop, |signal, edge, changes| {
                    // Nobody listens any more once the board was edited.
                    let _ = send.try_send((signal, (edge, changes)));
                });
                Ok(())
            });
            cx.spawn(async move |this, cx| {
                while let Ok(first) = found.recv().await {
                    // All that has come in by now goes in at once.
                    let some: Vec<_> = std::iter::once(first)
                        .chain(std::iter::from_fn(|| found.try_recv().ok()))
                        .collect();
                    let _ = this.update(cx, |this, cx| {
                        let reviewed = &mut this.simulation.lines.review;
                        reviewed.left = reviewed.left.saturating_sub(some.len());
                        reviewed.changes.extend(some);
                        reviewed.sort();
                        cx.notify();
                    });
                }
                if let Err(problems) = made.await {
                    let _ = this.update(cx, |this, cx| {
                        let reviewed = &mut this.simulation.lines.review;
                        (reviewed.problems, reviewed.left) = (problems, 0);
                        cx.notify();
                    });
                }
            })
        })
    }

    /// Shows a layer change on the board, with its signal lit.
    pub(in crate::simulate) fn show_layer_change(&mut self, signal: Signal, at: Point, cx: &mut Context<Self>) {
        self.show_signal(signal, cx);
        // Going through the list is no reason to leave it.
        self.set_scope(Scope::Board, cx);
        self.simulation.lines.review.shown = Some(at);
        self.paint_results(cx);
        self.go_to_place(at, None, cx);
    }
}
