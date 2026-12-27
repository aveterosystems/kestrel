//! The board as the router wants it. Making that takes longer than a frame on a large board, so it is done away
//! from the interface, as soon as it is likely to be needed.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_model::{Point, Rect};
use ecad_route::World;
use ecad_rules::Rules;
use gpui::{AppContext, Context};

use super::drag::Taking;
use crate::{checks::strokes_of, workspace::Workspace};

/// What the pointer asked for before the board was ready for it.
#[derive(Clone, Copy)]
pub(super) enum Wish {
    Track(Point),
    Pair(Point),
    Bus(Point),
    /// What a box holds, and where it ended.
    BusBox(Rect, Point),
    Tune(Point),
    Via(Point),
    TestPoint(Point),
    /// From where to where so far, and whether it was let go by then.
    Drag {
        from: Point,
        to: Point,
        taking: Taking,
        let_go: bool,
    },
}

impl Workspace {
    /// Makes the board ready for a tool that needs it.
    pub(crate) fn get_ready_to_route(&mut self, cx: &mut Context<Self>) {
        if self.lays_copper() {
            self.ready_world(cx);
        }
    }

    /// The nets or their classes have changed, so what was made ready no longer holds.
    pub(crate) fn rules_changed(&mut self, cx: &mut Context<Self>) {
        self.routing.world = None;
        self.net_rules.forget_rules();
        self.get_ready_to_route(cx);
    }

    /// The next edit after `revision` is none to the router, so what was made ready holds for it as well.
    pub(crate) fn routing_keeps_up(&mut self, revision: u64) {
        if let Some((ready, _)) = &mut self.routing.world
            && *ready == revision
        {
            *ready += 1;
        }
    }

    /// The board as it is now, for the router. `None` while that is being made.
    pub(crate) fn ready_world(&mut self, cx: &mut Context<Self>) -> Option<Arc<World>> {
        let now = self.editing.revision;
        let ready = self.routing.world.as_ref().filter(|ready| ready.0 == now);
        if let Some((_, world)) = ready {
            return Some(world.clone());
        }
        self.make_world(cx);
        None
    }

    /// The same for what only shows figures of it. Right after an edit it is still the board from before, which is soon
    /// put right, so that nothing goes and comes back with every figure that is typed.
    pub(crate) fn latest_world(&mut self, cx: &mut Context<Self>) -> Option<Arc<World>> {
        // It is asked for with every picture, so what has failed once is not tried again until the next edit.
        if self.routing.fault == Some(self.editing.revision) {
            return None;
        }
        let now = self.ready_world(cx);
        now.or_else(|| self.routing.world.as_ref().map(|(_, world)| world.clone()))
    }

    fn make_world(&mut self, cx: &mut Context<Self>) {
        let Ok(settings) = self.design.demands.board.clone() else {
            return;
        };
        if self.routing.making.is_some() {
            return;
        }
        // They are of the board as it was.
        self.routing.picked.clear();
        let revision = self.editing.revision;
        let board = self.editing.history().board().clone();
        let work = move || Arc::new(World::new(Arc::new(Rules::new(&board, &settings, strokes_of))));
        // A fault in this must not take down the board that is open.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.routing.making = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.routing.making = None;
                let Ok(world) = made else {
                    this.routing.wish = None;
                    this.routing.fault = Some(revision);
                    this.tracks_can_follow(cx);
                    return this.flash("Internal error. Routing isn't available on this board.", cx);
                };
                let old = this.routing.world.replace((revision, world));
                cx.background_spawn(async move { drop(old) }).detach();
                cx.notify();
                this.world_is_ready(cx);
            });
        }));
    }

    /// Does what was asked for in the meantime.
    fn world_is_ready(&mut self, cx: &mut Context<Self>) {
        if self.ready_world(cx).is_none() {
            return;
        }
        self.tracks_can_follow(cx);
        match self.routing.wish.take() {
            Some(Wish::Track(at)) => self.start_track(at, cx),
            Some(Wish::Pair(at)) => self.start_pair(at, cx),
            Some(Wish::Bus(at)) => self.click_for_bus(at, cx),
            Some(Wish::BusBox(area, at)) => self.box_for_bus(area, at, cx),
            Some(Wish::Tune(at)) => self.start_tune(at, cx),
            Some(Wish::Via(at)) => self.place_via(at, cx),
            Some(Wish::TestPoint(at)) => self.click_test_point(at, cx),
            Some(Wish::Drag {
                from,
                to,
                taking,
                let_go,
            }) => {
                self.begin_drag(from, taking, cx);
                self.follow_pointer(to, cx);
                if let_go {
                    self.land_drag(cx);
                }
            }
            None => {}
        }
        if let Some(at) = self.pointer_on_board() {
            self.follow_pointer(at, cx);
        }
    }
}
