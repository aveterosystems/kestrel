//! Stitching copper areas or a closed shape with vias on a grid, and shielding tracks with a row of vias either side.
//! A selected net stands for all its areas or tracks. The net and the pitch are chosen in the popover.

use ecad_actions::Action;
use ecad_edit::Item;
use ecad_model::NetId;
use ecad_route::ViaRows;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    overlays::{FoundKind, Popover},
    widgets::{boxed_chooser, heading, main_button, opens},
    workspace::{Selection, Workspace},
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
                "Adds a row of vias on both sides of the selected tracks or net.",
                "Shield",
            )
        } else {
            (
                "Stitch with vias",
                "Adds a grid of vias over the selected copper areas, closed shape or net.",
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
        let rows = ViaRows {
            net: self.copper_jobs.net,
            pitch: self.copper_jobs.pitch,
            size: None,
        };
        if shielding {
            let tracks = match self.selection {
                Selection::Net(_) => self.chosen_tracks().into_iter().map(Item::Track).collect(),
                _ => self.selected_on_board(),
            };
            return self.act(Action::Shield { tracks, rows }, cx);
        }
        let areas = self.areas_to_stitch();
        match areas.is_empty() {
            true => self.flash("Select a copper area, closed shape or net first.", cx),
            false => self.act(Action::Stitch { areas, rows }, cx),
        }
    }

    /// The selected areas and shapes, or all areas of the selected net. Nothing if anything else is selected as well.
    fn areas_to_stitch(&self) -> Vec<Item> {
        if let Selection::Net(net) = self.selection {
            let zones = self.design.board.zones.iter().zip(0..);
            let areas = zones.filter(|(zone, _)| zone.net == net && zone.keepout.is_none() && !zone.teardrop);
            return areas.map(|(_, n)| Item::Zone(n)).collect();
        }
        let chosen = self.selected_on_board();
        let is_area = |item: &Item| matches!(item, Item::Zone(_) | Item::Shape(_));
        if chosen.iter().all(is_area) { chosen } else { Vec::new() }
    }
}
