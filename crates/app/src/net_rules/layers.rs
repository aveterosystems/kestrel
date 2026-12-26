//! The layers that the tracks of nets may be on, as chips to switch off and on.

use ecad_model::NetId;
use ecad_rules::NetRules;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::{
    rows::{in_full, in_sentence},
    shown::{LAYERS, Shown, ShownLayer},
};
use crate::{
    widgets::{chip, rows::INSET, swatch},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn net_layers_row(&self, nets: &[NetId], shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let chips = shown.layers.iter().map(|layer| self.layer_chip(nets, layer, cx));
        let others = shown
            .layers
            .iter()
            .filter_map(|layer| Some((layer, layer.by.as_ref()?)));
        let others = others.map(|(layer, by)| {
            let words = format!("{} off by {}", self.short_layer(layer), in_sentence(by));
            div()
                .pt(px(4.))
                .text_size(px(12.))
                .text_color(self.theme.ink3)
                .child(words)
        });
        let body = div()
            .pl(px(INSET))
            .pb(px(4.))
            .child(div().flex().flex_wrap().gap(px(4.)).children(chips))
            .children(others);
        let clear = |own: &mut NetRules| own.layers_off = Default::default();
        let end = shown.is_set(LAYERS).then(|| self.clear_button(LAYERS, nets, clear, cx));
        self.net_row(LAYERS, body, end)
    }

    fn layer_chip(&self, nets: &[NetId], shown: &ShownLayer, cx: &mut Context<Self>) -> AnyElement {
        let (layer, on) = (shown.layer, shown.on);
        let name = self.short_layer(shown);
        let refused = shown.by.as_ref().filter(|_| on != Some(true));
        let refused = refused.map(|by| format!("{} keeps tracks off {name}.", in_full(by)));
        let (nets, selector) = (nets.to_vec(), format!("layer {name}"));
        chip(SharedString::from(selector.clone()), name, on, &self.theme)
            .debug_selector(move || selector)
            .child(swatch(self.colour_of(layer)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(why) = &refused {
                    return this.flash(why.clone(), cx);
                }
                let change = |_, own: &mut NetRules| {
                    match on {
                        Some(true) => own.layers_off.insert(layer),
                        _ => own.layers_off = own.layers_off.iter().filter(|off| *off != layer).collect(),
                    }
                    Ok(())
                };
                this.choose_net_rules(&nets, change, cx);
            }))
            .into_any_element()
    }

    /// The name of a copper layer without what all of them end in.
    fn short_layer(&self, shown: &ShownLayer) -> String {
        self.design.layer_name(shown.layer).trim_end_matches(".Cu").to_owned()
    }
}
