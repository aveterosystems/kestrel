//! Adding copper areas for supplies, for all that are worth one or for the nets that are selected.

use ecad_actions::{Action, SupplyOptions};
use ecad_model::LayerId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    overlays::{MenuLine, OverlayContent},
    widgets::{boxed_chooser, heading, main_button, opens},
    workspace::Workspace,
};

/// What the layer is called when the program picks it.
const PICKED: &str = "Power layer, or side of the parts";

impl Workspace {
    pub(crate) fn supply_areas_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let small = |text: &'static str| div().text_size(px(12.)).text_color(theme.ink3).child(text);
        let selected = self.nets_selected().len();
        let add = main_button("addsupplyareas", "Add", &theme)
            .debug_selector(|| "addsupplyareas".into())
            .w_full()
            .mt(px(10.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.add_supply_areas(cx);
            }));
        vec![
            heading("Add supply areas").into_any_element(),
            self.which_nets(
                selected,
                "All supplies",
                "Those that carry 0.25 A or more, or all if no loads are set. Select nets to add only theirs.",
                cx,
            ),
            small("Layer").mt(px(8.)).mb(px(1.)).into_any_element(),
            self.supply_layer_chooser(cx),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&[Figure::SupplyClearance], window, cx))
                .into_any_element(),
            small("Add them before routing. Tracks join the pads they leave.")
                .mt(px(8.))
                .into_any_element(),
            add.into_any_element(),
        ]
    }

    fn supply_layer_chooser(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.copper_jobs.supplies.layer;
        let name = now.map_or(PICKED, |layer| self.design.layer_name(layer)).to_owned();
        let button = boxed_chooser("supplylayer", "Layer", name, &self.theme).debug_selector(|| "supplylayer".into());
        let layers: Vec<_> = self.design.board.copper().collect();
        opens(button, cx, move |this, at, window, cx| {
            let choices = std::iter::once(None).chain(layers.iter().copied().map(Some));
            let line = |layer: Option<LayerId>| {
                let name = layer.map_or(PICKED, |layer| this.design.layer_name(layer)).to_owned();
                let line = MenuLine::new(name, move |this, _, cx| {
                    this.copper_jobs.supplies.layer = layer;
                    cx.notify();
                });
                Some(line.on(now == layer))
            };
            let list = choices.map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        })
        .into_any_element()
    }

    fn add_supply_areas(&mut self, cx: &mut Context<Self>) {
        let nets = match self.autorouting.all {
            true => Vec::new(),
            false => self.nets_selected(),
        };
        let options = SupplyOptions {
            nets,
            ..self.copper_jobs.supplies.clone()
        };
        self.act(Action::AddSupplyAreas(options), cx);
    }
}
