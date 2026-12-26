//! Working out what is joined on the board, away from the interface.

use std::{
    collections::HashSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_connect::{Connectivity, ItemId};
use ecad_edit::Item;
use ecad_model::Point;
use gpui::{AppContext, Context, Task};

use crate::{design::connections::Connections, workspace::Workspace};

impl Workspace {
    /// Starts over with the design that is open now. Until it is done, nothing is said about what is to route. The
    /// checks wait for it, so that the board is on screen before they begin.
    pub(crate) fn connect(&mut self, cx: &mut Context<Self>) {
        self.connections = None;
        self.connecting = None;
        self.connect_again = false;
        if !self.design.has_board {
            self.check_all(cx);
            return;
        }
        let design = self.design.clone();
        self.work_out(
            move || Connections::new(Connectivity::new(&design.board), &design.board),
            false,
            cx,
        );
    }

    /// Brings them up to date with the board as it is now, with whatever is carried where it is now.
    pub(crate) fn connect_changed(&mut self, cx: &mut Context<Self>) {
        if self.connecting.is_some() {
            self.connect_again = true;
            return;
        }
        // Without any there was a fault, and that has been said.
        let Some(from) = self.connections.clone() else { return };
        let board = self.editing.history().board().clone();
        let carried = self.editing.carried.clone();
        let is_carried = carried.is_some();
        let work = move || {
            let by = carried.as_ref().map_or(Point::ZERO, |c| c.by);
            let moving: HashSet<Item> = carried.iter().flat_map(|c| c.items()).copied().collect();
            let board = carried.map_or(board.clone(), |c| c.landed(&board));
            let mut state = from.state.clone();
            state.update(&board);
            let mut now = Connections::new(state, &board);
            if !moving.is_empty() {
                now = now.pulled(|end| moving.contains(&holder(end)), by);
            }
            let lines = (*now.ratsnest).clone().sharing(&from.ratsnest);
            now.ratsnest = Arc::new(lines);
            now
        };
        self.work_out(work, is_carried, cx);
    }

    /// What is joined, if that is known for the board as it is now.
    pub(crate) fn current_connections(&self) -> Option<&Arc<Connections>> {
        self.connections.as_ref().filter(|_| self.connecting.is_none())
    }

    fn work_out(
        &mut self,
        work: impl FnOnce() -> Connections + Send + 'static,
        is_carried: bool,
        cx: &mut Context<Self>,
    ) {
        // A fault in this must not take down the board that is open.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        let taken_in: Task<()> = cx.spawn(async move |this, cx| {
            let found = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.connecting = None;
                let is_first = this.connections.is_none();
                match found {
                    Ok(found) => {
                        let old = this.connections.replace(Arc::new(found));
                        // Freeing those of a big board takes most of a frame.
                        cx.background_spawn(async move { drop(old) }).detach();
                        // The tables show what holds for the board, and not for every step of a move.
                        this.connected += u64::from(!is_carried);
                        if !is_carried {
                            this.fill_to_route(cx);
                        }
                    }
                    Err(_) => {
                        this.connections = None;
                        this.flash("Couldn't find the unrouted connections.", cx);
                    }
                }
                if std::mem::take(&mut this.connect_again) {
                    this.connect_changed(cx);
                } else {
                    this.connections_followed(cx);
                }
                // After an edit they follow once the board has settled.
                if is_first {
                    this.check_all(cx);
                }
            });
        });
        self.connecting = Some(taken_in);
    }
}

/// What to edit to move a piece of copper.
fn holder(copper: ItemId) -> Item {
    match copper {
        ItemId::Track(n) => Item::Track(n as u32),
        ItemId::Via(n) => Item::Via(n as u32),
        ItemId::Pad { footprint, .. } | ItemId::Drawn { footprint, .. } => Item::Footprint(footprint as u32),
        ItemId::Shape(n) => Item::Shape(n as u32),
        ItemId::Fill { zone, .. } => Item::Zone(zone as u32),
    }
}
