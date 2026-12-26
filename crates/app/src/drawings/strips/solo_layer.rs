//! A copper layer held down in the strip shows alone until it is let go. A short press picks it to work on.

use gpui::Context;

use crate::{widgets::ms, workspace::Workspace};

/// A layer being held, and once it shows alone, what showed before and the layer worked on.
pub(crate) struct SoloLayer {
    was: Option<(Vec<bool>, usize)>,
    /// Whether this press showed the layer alone, so it does not also pick it.
    alone: bool,
    _timer: gpui::Task<()>,
}

impl Workspace {
    /// Starts the wait after which the layer shows alone. A press whose end never came, let go outside the window
    /// or while another app had it, first puts back what it changed, so no layer stays hidden.
    pub(super) fn hold_layer(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some((seen, layer)) = self.solo.take().and_then(|solo| solo.was) {
            (self.board_shows.seen, self.board_shows.layer) = (seen, layer);
        }
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(350)).await;
            let _ = this.update(cx, |this, cx| this.show_alone(i, cx));
        });
        self.solo = Some(SoloLayer {
            was: None,
            alone: false,
            _timer: timer,
        });
    }

    /// Ends a press on layer `i`: a layer shown alone goes back to how it was, and a short `click` picks the layer.
    /// A press can end twice, let go over a tooltip and clicked, so the second time changes nothing.
    pub(super) fn release_layer(&mut self, i: usize, click: bool, cx: &mut Context<Self>) {
        let Some(solo) = &mut self.solo else {
            if click {
                self.set_layer(i, cx);
            }
            return;
        };
        solo._timer = gpui::Task::ready(());
        let alone = solo.alone;
        if let Some((seen, layer)) = solo.was.take() {
            (self.board_shows.seen, self.board_shows.layer) = (seen, layer);
            cx.notify();
        }
        if click && !alone {
            self.set_layer(i, cx);
        }
    }

    fn show_alone(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(solo) = &mut self.solo else { return };
        let shows = &mut self.board_shows;
        let alone = (0..shows.seen.len()).map(|k| k == i).collect();
        // The layer worked on is always drawn, so the held one stands in for it.
        solo.was = Some((
            std::mem::replace(&mut shows.seen, alone),
            std::mem::replace(&mut shows.layer, i),
        ));
        solo.alone = true;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use crate::{example, workspace::tests::open};

    #[gpui::test]
    fn a_held_layer_is_drawn_alone_and_letting_go_puts_back_the_layer_worked_on(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        view.update(cx, |w, cx| {
            let count = w.board_shows.seen.len();
            assert!(count > 1);
            w.hold_layer(1, cx);
            w.show_alone(1, cx);
            assert_eq!(w.board_shows.layer, 1);
            assert_eq!(w.board_shows.seen, (0..count).map(|k| k == 1).collect::<Vec<_>>());
            // Let go over the tooltip, then clicked: both end the press, and only the first does anything.
            w.release_layer(1, false, cx);
            w.release_layer(1, true, cx);
            assert_eq!(
                (w.board_shows.layer, w.board_shows.seen.clone()),
                (0, vec![true; count])
            );
            // A short press picks the layer to work on.
            w.hold_layer(1, cx);
            w.release_layer(1, true, cx);
            assert_eq!(w.board_shows.layer, 1);
        });
    }

    #[gpui::test]
    fn a_press_whose_end_was_lost_is_put_back_by_the_next_and_a_click_only_picks(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        view.update(cx, |w, cx| {
            let count = w.board_shows.seen.len();
            w.hold_layer(2, cx);
            w.show_alone(2, cx);
            // The mouse was let go where the strip never heard of it, then the layer is clicked again.
            w.hold_layer(2, cx);
            w.release_layer(2, true, cx);
            assert_eq!(
                (w.board_shows.layer, w.board_shows.seen.clone()),
                (2, vec![true; count])
            );
        });
    }
}
