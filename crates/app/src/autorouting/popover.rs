//! The choices for routing nets, in the popover that the command opens.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    widgets::{Seg, choice, heading, main_button, seg, tick, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn autoroute_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let selected = self.open_nets_selected();
        let board = self.editing.history().board().clone();
        let layers: Vec<_> = board.copper().collect();
        let mut rows = vec![heading("Route nets").into_any_element()];
        if selected.is_empty() {
            let small = div().text_size(px(12.)).text_color(theme.ink3);
            rows.push(
                small
                    .child("All open nets. Select some to route only those.")
                    .into_any_element(),
            );
        } else {
            let names = [format!("Selected, {}", selected.len()), "All open".to_owned()];
            let chosen = Some(usize::from(self.autorouting.all));
            let pick = |this: &mut Self, n, _: &mut Window, cx: &mut Context<Self>| {
                this.autorouting.all = n == 1;
                cx.notify();
            };
            rows.push(
                seg(
                    "autonets",
                    Seg::Wide,
                    names.map(choice).into(),
                    chosen,
                    &theme,
                    cx,
                    pick,
                )
                .into_any_element(),
            );
        }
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
}
