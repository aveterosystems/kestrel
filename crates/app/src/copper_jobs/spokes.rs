//! Adding the thermal spokes that pads in copper areas lack, with other tracks moved out of the way or not.

use ecad_actions::Action;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{
    widgets::{heading, main_button, tick},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn spokes_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let small = |text: &'static str| div().text_size(px(12.)).text_color(theme.ink3).child(text);
        let moves = tick(
            "spokesmove",
            "Move tracks to make room",
            self.copper_jobs.move_tracks,
            &theme,
        )
        .debug_selector(|| "spokesmove".into())
        .on_click(cx.listener(|this, _, _, cx| {
            this.copper_jobs.move_tracks = !this.copper_jobs.move_tracks;
            cx.notify();
        }));
        let add = main_button("addspokes", "Add", &theme)
            .debug_selector(|| "addspokes".into())
            .w_full()
            .mt(px(10.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                let move_tracks = this.copper_jobs.move_tracks;
                this.act(Action::AddSpokes { move_tracks }, cx);
            }));
        vec![
            heading("Add missing thermal spokes").into_any_element(),
            small("All pads with too few spokes, on the whole board.").into_any_element(),
            div().mt(px(6.)).flex().child(moves).into_any_element(),
            small("Locked tracks stay.").mt(px(2.)).into_any_element(),
            add.into_any_element(),
        ]
    }
}
