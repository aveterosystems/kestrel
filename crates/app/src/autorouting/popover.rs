//! The choices for routing nets, in the popover that the command opens, and which nets it is for.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    widgets::{Seg, choice, heading, main_button, seg, tick, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn autoroute_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let selected = self.open_nets_selected();
        let board = self.editing.history().board().clone();
        let layers: Vec<_> = board.copper().collect();
        let mut rows = vec![
            heading("Route nets").into_any_element(),
            self.which_nets(
                selected.len(),
                "All open",
                "All open nets. Select some to route only those.",
                cx,
            ),
        ];
        rows.push(heading("Layers").into_any_element());
        rows.extend(layers.iter().filter_map(|&layer| {
            let name = board.layers.get(layer.0 as usize)?.name.to_string();
            let is_on = !self.autorouting.without.contains(layer);
            let tick = tick(("autolayer", layer.0 as usize), name, is_on, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.autorouting.without.0 ^= 1u128 << layer.0;
                    cx.notify();
                },
            ));
            Some(div().mt(px(4.)).flex().child(tick).into_any_element())
        }));
        rows.push(heading("Differential pairs").into_any_element());
        let pairs = tick("autopairs", "Lay side by side", !self.autorouting.pairs_apart, &theme)
            .debug_selector(|| "autopairs".into())
            .tooltip(tip(
                &theme,
                "Those whose net class has a pair gap of its own",
                String::new(),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.autorouting.pairs_apart ^= true;
                cx.notify();
            }));
        rows.push(div().mt(px(4.)).flex().child(pairs).into_any_element());
        // For some nets it is those that were chosen, and nothing round them.
        if self.autorouting.all {
            rows.push(heading("Supplies").into_any_element());
            let areas = tick(
                "autosupplies",
                "Areas for all supplies",
                self.adds_supply_areas(),
                &theme,
            )
            .debug_selector(|| "autosupplies".into())
            .tooltip(tip(
                &theme,
                "For those that carry 0.25 A or more, or all if no loads are set. On by itself where a layer is for power.",
                String::new(),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.autorouting.supply_areas = Some(!this.adds_supply_areas());
                cx.notify();
            }));
            rows.push(div().mt(px(4.)).flex().child(areas).into_any_element());
            let path = tick(
                "autopath",
                "Areas along the power path",
                self.adds_path_areas(),
                &theme,
            )
            .debug_selector(|| "autopath".into())
            .tooltip(tip(
                &theme,
                "From the plug over fuses, diodes and coils to the converter, and out of it. Off by itself on two layers, \
                 unless a load takes more than a wide track carries.",
                String::new(),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.autorouting.path_areas = Some(!this.adds_path_areas());
                cx.notify();
            }));
            rows.push(div().mt(px(4.)).flex().child(path).into_any_element());
        }
        let limit = self.figure_boxes(&[Figure::SupplyWidth, Figure::RouteMinutes], window, cx);
        rows.push(div().mt(px(8.)).child(limit).into_any_element());
        let has_layer = layers.iter().any(|&layer| !self.autorouting.without.contains(layer));
        let go = main_button("autoroutenow", "Route", &theme)
            .debug_selector(|| "autoroutenow".into())
            .w_full()
            .mt(px(12.))
            .when(!has_layer, |button| button.opacity(0.5))
            .when(has_layer, |button| {
                button.on_click(cx.listener(|this, _, window, cx| {
                    this.close_overlay(window, cx);
                    this.autoroute(cx);
                }))
            });
        rows.push(go.into_any_element());
        rows
    }

    /// Whether it is for the nets that are selected or for all. With none selected it only says so.
    pub(crate) fn which_nets(
        &self,
        selected: usize,
        all: &'static str,
        none_selected: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        if selected == 0 {
            let small = div().text_size(px(12.)).text_color(theme.ink3);
            return small.child(none_selected).into_any_element();
        }
        let names = [format!("Selected, {selected}"), all.to_owned()];
        let chosen = Some(usize::from(self.autorouting.all));
        let pick = |this: &mut Self, n, _: &mut Window, cx: &mut Context<Self>| {
            this.autorouting.all = n == 1;
            cx.notify();
        };
        seg("autonets", Seg::Wide, names.map(choice).into(), chosen, theme, cx, pick).into_any_element()
    }
}
