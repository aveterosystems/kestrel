//! Tidying tracks: what it would change is worked out as soon as the popover opens and shown there by kind, and one
//! click does it as one step.

use ecad_route::{TidyKind, Tidying, tidy_tracks};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::counted;
use crate::{
    widgets::{heading, main_button, tick},
    workspace::Workspace,
};

/// Each kind of change, in the order shown, with what it is called.
const KINDS: [(TidyKind, &str); 6] = [
    (TidyKind::TwiceTrack, "Tracks laid twice"),
    (TidyKind::NoLength, "Tracks of no length"),
    (TidyKind::Joined, "Tracks joined in a line"),
    (TidyKind::Dangling, "Tracks that lead nowhere"),
    (TidyKind::TwiceVia, "Vias placed twice"),
    (TidyKind::ViaInPad, "Vias in through-hole pads"),
];

impl Workspace {
    /// Works out, away from the interface, what tidying the board as it is now would do.
    pub(super) fn look_at_tidying(&mut self, cx: &mut Context<Self>) {
        let revision = self.editing.revision;
        let board = self.editing.history().board().clone();
        let what = self.copper_jobs.tidying;
        self.copper_jobs.tidy = None;
        let job = cx.background_spawn(async move { tidy_tracks(&board, what) });
        self.copper_jobs.working = Some(cx.spawn(async move |this, cx| {
            let tidy = job.await;
            let _ = this.update(cx, |this, cx| {
                this.copper_jobs.working = None;
                if this.editing.revision == revision && this.copper_jobs.tidying == what {
                    this.copper_jobs.tidy = Some((revision, tidy));
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn tidy_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let what = self.copper_jobs.tidying;
        let choice = |id: &'static str, name: &'static str, on: bool, change: fn(&mut Tidying)| {
            tick(id, name, on, &theme).on_click(cx.listener(move |this, _, _, cx| {
                change(&mut this.copper_jobs.tidying);
                this.look_at_tidying(cx);
                cx.notify();
            }))
        };
        let ticks = [
            choice("tidyvias", "Vias", what.vias, |t| t.vias = !t.vias),
            choice("tidytracks", "Tracks", what.tracks, |t| t.tracks = !t.tracks),
            choice("tidydangling", "Tracks that lead nowhere", what.dangling, |t| {
                t.dangling = !t.dangling
            }),
        ];
        let small = || div().text_size(px(12.)).text_color(theme.ink3);
        let tidy = self
            .copper_jobs
            .tidy
            .as_ref()
            .filter(|(at, _)| *at == self.editing.revision);
        let found: Vec<AnyElement> = match tidy.map(|(_, tidy)| &tidy.done) {
            None => vec![small().child("Looking at the tracks…").into_any_element()],
            Some(done) if done.is_empty() => vec![small().child("There is nothing to tidy.").into_any_element()],
            Some(done) => KINDS
                .iter()
                .filter_map(|&(kind, name)| {
                    let n = done.iter().filter(|d| d.kind == kind).count();
                    (n > 0).then(|| {
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(13.))
                            .child(name)
                            .child(div().text_color(theme.ink2).child(n.to_string()))
                            .into_any_element()
                    })
                })
                .collect(),
        };
        let can_tidy = tidy.is_some_and(|(_, tidy)| tidy.command.is_some());
        let button = main_button("tidynow", "Tidy", &theme)
            .debug_selector(|| "tidynow".into())
            .w_full()
            .mt(px(10.))
            .when(!can_tidy, |b| b.opacity(0.5))
            .on_click(cx.listener(|this, _, window, cx| this.tidy_now(window, cx)));
        vec![
            heading("Tidy tracks").into_any_element(),
            div().children(ticks).into_any_element(),
            small()
                .mt(px(8.))
                .mb(px(2.))
                .child("What will change")
                .into_any_element(),
            div().flex().flex_col().gap(px(2.)).children(found).into_any_element(),
            button.into_any_element(),
        ]
    }

    fn tidy_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tidy = self
            .copper_jobs
            .tidy
            .take()
            .filter(|(at, _)| *at == self.editing.revision);
        let Some((_, tidy)) = tidy else { return };
        let Some(command) = tidy.command else { return };
        self.close_overlay(window, cx);
        self.edit(&command, cx);
        self.flash(
            format!("Tidied: {}.", counted(tidy.done.len(), "change", "changes")),
            cx,
        );
    }
}
