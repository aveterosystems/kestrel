//! How whole the ground is. It needs nothing from the user, so it is worked out by itself each time the board has
//! settled after a change.
//!
//! - `marks`: the ways back on the board, by their number in the panel
//! - The figures are in `panel/ground.rs`

mod marks;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_check::ground::{Detour, Ground, Return};
use ecad_model::{LayerId, Point, Rect, mm};
use gpui::{Context, Task};

use crate::{
    background::{in_background, on_few_cores},
    simulate::panel::FEW,
    workspace::Workspace,
};

/// What is known of the ground of the board.
#[derive(Default)]
pub(super) struct GroundFound {
    pub found: Option<Arc<Ground>>,
    /// The board was changed since, and the next answer is on its way.
    pub is_old: bool,
    /// What the user went to last.
    pub shown: Option<Shown>,
    work: Option<Task<()>>,
    /// The board has changed since that began.
    again: bool,
}

/// One thing in the lists of the panel, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    Run(usize),
    Cut(usize),
    Return(usize),
}

/// The list of the ways back, which can be shown in full.
pub(super) const WAYS_BACK: &str = "ways back";

impl Workspace {
    /// Looks at the ground of the board as it is now. What was found before stays until it is done. A look on its way
    /// ends first, so that quick edits of a large board don't pile up.
    pub(crate) fn look_at_ground(&mut self, cx: &mut Context<Self>) {
        if !self.design.has_board {
            return;
        }
        if self.simulation.ground.work.is_some() {
            self.simulation.ground.again = true;
            return;
        }
        let board = self.design.board.clone();
        let found = in_background(move || on_few_cores(|| Ground::of(&board)), cx);
        self.simulation.ground.work = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let ground = &mut this.simulation.ground;
                let same = ground.found.as_deref() == found.as_ref();
                let again = ground.again;
                *ground = GroundFound {
                    shown: ground.shown.filter(|_| same),
                    found: found.map(Arc::new),
                    is_old: again,
                    ..GroundFound::default()
                };
                if again {
                    this.look_at_ground(cx);
                }
                cx.notify();
            });
        }));
    }

    /// Puts the ground layer on top, where its cuts can be seen.
    pub(super) fn bring_up_ground(&mut self, cx: &mut Context<Self>) {
        let layers = self.simulation.ground.found.as_ref().map(|ground| &ground.layers);
        let first = layers.and_then(|layers| self.design.copper_at(*layers.first()?));
        if let Some(layer) = first {
            self.set_layer(layer, cx);
        }
    }

    /// The ways back that the panel lists now, the worst first.
    pub(super) fn listed_ways_back(&self) -> &[Return] {
        let all = self
            .simulation
            .ground
            .found
            .as_ref()
            .map_or(&[][..], |ground| &ground.returns);
        match self.simulation.all.contains(WAYS_BACK) {
            true => all,
            false => &all[..all.len().min(FEW)],
        }
    }

    /// Goes to something in the lists, on its layer.
    pub(super) fn show_on_ground(&mut self, what: Shown, cx: &mut Context<Self>) {
        let Some((layer, points)) = self.simulation.ground.place_of(what) else {
            return;
        };
        self.simulation.ground.shown = Some(what);
        if let Some(layer) = self.design.copper_at(layer) {
            self.set_layer(layer, cx);
        }
        self.reveal_on_board(Rect::around(points).grown(mm(4.)), cx);
        cx.notify();
    }
}

impl GroundFound {
    fn place_of(&self, what: Shown) -> Option<(LayerId, Vec<Point>)> {
        let found = self.found.as_ref()?;
        Some(match what {
            Shown::Run(n) => found.runs.get(n).map(|run| (run.layer, run.ends.to_vec()))?,
            Shown::Cut(n) => found.cuts.get(n).map(|cut| (cut.layer, cut.ends.to_vec()))?,
            Shown::Return(n) => {
                let worst = found.returns.get(n)?.detours.first()?;
                (worst.layer, whole_loop(worst))
            }
        })
    }
}

/// The way that the current should go and the one that it goes.
fn whole_loop(detour: &Detour) -> Vec<Point> {
    let way = detour.way.iter().flat_map(|way| &way.points);
    detour.over.iter().chain(way).copied().collect()
}
