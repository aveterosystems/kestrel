//! Giving pads vias of their own to the areas of their net on other layers, for one net or for all.

use ecad_actions::Action;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{
    overlays::{FoundKind, Popover},
    widgets::{boxed_chooser, heading, main_button, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn pad_vias_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let small = |text: &'static str| div().text_size(px(12.)).text_color(theme.ink3).child(text);
        let net = match self.copper_jobs.net {
            Some(net) => self.design.net_name(net).to_owned(),
            None => "All with an area".to_owned(),
        };
        let chooser = opens(
            boxed_chooser("vianet", "Net", net, &theme),
            cx,
            |this, _, window, cx| {
                this.copper_jobs.choosing_net = Some(Popover::PadVias);
                this.open_palette(Some(FoundKind::ViaNet), window, cx)
            },
        );
        let add = main_button("addpadvias", "Add", &theme)
            .debug_selector(|| "addpadvias".into())
            .w_full()
            .mt(px(10.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                let nets = this.copper_jobs.net.into_iter().collect();
                this.act(Action::AddPadVias { nets }, cx);
            }));
        vec![
            heading("Add vias at pads").into_any_element(),
            small(
                "From each pad to the area on another layer. Pads under chips get a grid, and areas join them solid.",
            )
            .mb(px(8.))
            .into_any_element(),
            small("Net").mb(px(1.)).into_any_element(),
            chooser.into_any_element(),
            small("Via size comes from the rules.").mt(px(8.)).into_any_element(),
            add.into_any_element(),
        ]
    }
}
