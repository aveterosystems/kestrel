//! Working out what is joined on the board, away from the interface.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_connect::Connectivity;
use gpui::{AppContext, Context};

use crate::{design::connections::Connections, workspace::Workspace};

impl Workspace {
    /// Starts over with the design that is open now. Until it is done, nothing is said about what is to route. The
    /// checks wait for it, so that the board is on screen before they begin.
    pub(super) fn connect(&mut self, cx: &mut Context<Self>) {
        self.connections = None;
        self.connecting = None;
        if !self.design.has_board {
            self.check_all(cx);
            return;
        }
        let design = self.design.clone();
        let work = move || Connections::new(Connectivity::new(&design.board), &design.board);
        // A fault in this must not take down the board that is open.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.connecting = Some(cx.spawn(async move |this, cx| {
            let found = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                match found {
                    Ok(found) => this.connections = Some(Arc::new(found)),
                    Err(_) => this.flash("What is still to route could not be worked out.", cx),
                }
                this.check_all(cx);
            });
        }));
    }
}
