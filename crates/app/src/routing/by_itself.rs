//! Finishing a track without the pointer. Where there is no way that can take a second, so it is looked for away
//! from the interface.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, atomic::AtomicBool, atomic::Ordering},
};

use ecad_edit::Command;
use ecad_model::NetId;
use ecad_route::{Laid, Unfinished};
use gpui::{AppContext, Context, Task};

use super::{UnderWay, picture::picture, way::Track};
use crate::workspace::Workspace;

/// A track that is looking for its way.
pub(super) struct Search {
    pub stop: Arc<AtomicBool>,
    pub net: NetId,
    /// What clicks had fixed before.
    pub fixed: Laid,
    command: Option<Command>,
    _task: Task<()>,
}

impl Workspace {
    pub(super) fn finish_by_itself(&mut self, cx: &mut Context<Self>) {
        let Some(connections) = self.current_connections().cloned() else {
            return self.flash("What is joined is still being worked out. Try again in a moment.", cx);
        };
        let mut track = match self.routing.now.take() {
            Some(UnderWay::Track(track)) => track,
            other => return self.routing.now = other,
        };
        let (net, fixed, command) = (track.route.net(), track.preview.fixed.clone(), track.route.command());
        let stop = Arc::new(AtomicBool::new(false));
        let watched = stop.clone();
        let work = move || {
            let found = track.route.finish(&connections.state, &watched);
            (track, found)
        };
        // A fault in this must not take down the board that is open.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() });
        let task = cx.spawn(async move |this, cx| {
            let made = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| this.search_ended(made, cx));
        });
        self.routing.now = Some(UnderWay::Search(Search {
            stop,
            net,
            fixed,
            command,
            _task: task,
        }));
        cx.notify();
    }

    fn search_ended(&mut self, made: Option<(Box<Track>, Result<(), Unfinished>)>, cx: &mut Context<Self>) {
        let was_stopped = match &self.routing.now {
            Some(UnderWay::Search(search)) => search.stop.load(Ordering::Relaxed),
            _ => return,
        };
        let Some((mut track, found)) = made else {
            self.flash("There is a fault in this program. No way was found.", cx);
            return self.lay_before_search(cx);
        };
        track.preview = track.route.preview();
        self.routing.now = Some(UnderWay::Track(track));
        match found {
            Ok(()) => return self.lay_track(true, cx),
            Err(_) if was_stopped => {}
            Err(why) => self.flash(why.to_string(), cx),
        }
        if let Some(at) = self.pointer_on_board() {
            self.follow_pointer(at, cx);
        }
    }

    /// Lays what clicks had fixed before the search.
    pub(super) fn lay_before_search(&mut self, cx: &mut Context<Self>) {
        let Some(UnderWay::Search(search)) = self.routing.now.take() else {
            return;
        };
        match search.command {
            Some(command) => {
                self.lay(&command, picture(&[&search.fixed], 0, &[]), cx);
            }
            None => self.nothing_under_way(cx),
        }
        self.put_light_out(cx);
    }
}
