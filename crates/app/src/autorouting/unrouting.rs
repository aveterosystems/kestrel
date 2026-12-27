//! Taking away the tracks and vias of the nets that are selected, or of all.

use ecad_actions::Action;
use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::Popover,
    widgets::{heading, main_button},
    workspace::Workspace,
};

impl Workspace {
    /// Why there is nothing to unroute now.
    pub(crate) fn why_not_unroute(&self) -> Option<&'static str> {
        let board = &self.design.board;
        (board.tracks.is_empty() && board.vias.is_empty()).then_some("No tracks on this board.")
    }

    /// Opens the choices for unrouting nets.
    pub(crate) fn ask_to_unroute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        self.autorouting.all = self.nets_selected().is_empty();
        self.open_popover(Popover::Unroute, None, window, cx);
    }

    pub(crate) fn unroute_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let selected = self.nets_selected().len();
        let go = main_button("unroutenow", "Unroute", &theme)
            .debug_selector(|| "unroutenow".into())
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.unroute(cx);
            }));
        let note = div().mt(px(8.)).text_size(px(12.)).text_color(theme.ink3);
        vec![
            heading("Unroute nets").into_any_element(),
            self.which_nets(selected, "All", "All nets. Select some to unroute only those.", cx),
            note.child("Removes their tracks and vias. Locked ones stay.")
                .into_any_element(),
            go.into_any_element(),
        ]
    }

    fn unroute(&mut self, cx: &mut Context<Self>) {
        let nets = match self.autorouting.all {
            true => (1..self.design.board.nets.len()).map(|n| NetId(n as _)).collect(),
            false => self.nets_selected(),
        };
        self.act(Action::Unroute { nets }, cx);
    }
}
