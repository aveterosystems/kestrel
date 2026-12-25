//! A copper layer held down in the strip shows alone until it is let go.

use gpui::Context;

use crate::{widgets::ms, workspace::Workspace};

/// A layer being held, and what showed before it showed alone.
pub(crate) struct SoloLayer {
    was: Option<Vec<bool>>,
    _timer: gpui::Task<()>,
}

impl Workspace {
    /// Starts the wait after which the layer shows alone.
    pub(super) fn hold_layer(&mut self, i: usize, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(350)).await;
            let _ = this.update(cx, |this, cx| {
                let alone = (0..this.board_shows.seen.len()).map(|k| k == i).collect();
                let was = std::mem::replace(&mut this.board_shows.seen, alone);
                if let Some(s) = &mut this.solo {
                    s.was = Some(was);
                }
                cx.notify();
            });
        });
        self.solo = Some(SoloLayer {
            was: None,
            _timer: timer,
        });
    }

    /// Puts back what showed before the layer was held.
    pub(super) fn release_layer(&mut self, cx: &mut Context<Self>) {
        if let Some(was) = self.solo.take().and_then(|s| s.was) {
            self.board_shows.seen = was;
            cx.notify();
        }
    }
}
