//! Stitching a copper area or a closed shape with vias on a grid, and shielding tracks with a row of vias either
//! side. The net and the pitch are chosen in the popover.

use ecad_actions::Action;
use ecad_edit::Item;
use ecad_model::NetId;
use ecad_route::ViaRows;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    overlays::{FoundKind, Popover},
    widgets::{boxed_chooser, heading, main_button, opens},
    workspace::Workspace,
};

impl Workspace {
    /// The popover for stitching when `shielding` is false, and for shielding when it is true.
    pub(crate) fn via_rows_popover(
        &mut self,
        shielding: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let (title, about, go) = if shielding {
            (
                "Shield with vias",
                "Adds a row of vias on both sides of the selected tracks.",
                "Shield",
            )
        } else {
            (
                "Stitch with vias",
                "Adds a grid of vias over the selected copper area or closed shape.",
                "Stitch",
            )
        };
        let net = match self.copper_jobs.net {
            Some(net) => self.design.net_name(net).to_owned(),
            None if shielding => "Choose a net".to_owned(),
            None => "Same net as the area".to_owned(),
        };
        let pop = if shielding { Popover::Shield } else { Popover::Stitch };
        let chooser = opens(
            boxed_chooser("vianet", "Net", net, &theme),
            cx,
            move |this, _, window, cx| {
                this.copper_jobs.choosing_net = Some(pop);
                this.open_palette(Some(FoundKind::ViaNet), window, cx)
            },
        );
        let place = main_button("placerows", go, &theme)
            .debug_selector(|| "placerows".into())
            .w_full()
            .mt(px(10.))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_overlay(window, cx);
                this.place_via_rows(shielding, cx);
            }));
        let small = |text: &'static str| div().text_size(px(12.)).text_color(theme.ink3).child(text);
        vec![
            heading(title).into_any_element(),
            small(about).mb(px(8.)).into_any_element(),
            small("Net").mb(px(1.)).into_any_element(),
            chooser.into_any_element(),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&[Figure::Pitch], window, cx))
                .into_any_element(),
            small("Via size comes from the rules.").mt(px(8.)).into_any_element(),
            place.into_any_element(),
        ]
    }

    /// Takes the net chosen in the palette, and opens the popover again.
    pub(crate) fn give_via_net(&mut self, net: NetId, window: &mut Window, cx: &mut Context<Self>) {
        self.copper_jobs.net = Some(net).filter(|&net| net != NetId::NONE);
        if let Some(pop) = self.copper_jobs.choosing_net.take() {
            self.open_popover(pop, None, window, cx);
        }
    }

    fn place_via_rows(&mut self, shielding: bool, cx: &mut Context<Self>) {
        let chosen = self.selected_on_board();
        let rows = ViaRows {
            net: self.copper_jobs.net,
            pitch: self.copper_jobs.pitch,
            size: None,
        };
        if shielding {
            return self.act(Action::Shield { tracks: chosen, rows }, cx);
        }
        match chosen[..] {
            [Item::Zone(_) | Item::Shape(_)] => self.act(Action::Stitch { areas: chosen, rows }, cx),
            _ => self.flash("Select one copper area or closed shape first.", cx),
        }
    }
}
