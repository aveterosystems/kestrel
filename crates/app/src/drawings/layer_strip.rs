//! The strip under the board: a tab for each copper layer, then how the other layers are drawn and what else the
//! board shows. It is always there while the board is, in the same place, so nothing moves from view to view.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Stateful, Styled, div, prelude::*, px};

use crate::{
    drawings::shows::OtherLayers,
    layout::Rect,
    overlays::Popover,
    widgets::{Seg, choice, opens, place, press, quiet, seg, swatch, tip},
    workspace::Workspace,
};

impl Workspace {
    /// The strip in `rect`, or nothing when there is no room for it.
    pub(crate) fn layer_strip(&self, rect: Rect, cx: &mut Context<Self>) -> Option<AnyElement> {
        if rect.h < 1. || rect.w < 1. {
            return None;
        }
        let theme = &self.theme;
        let radius = px(self.corner_radius());
        let strip = place(rect)
            .id("layerstrip")
            .role(Role::Toolbar)
            .aria_label("Layers")
            .rounded_bl(radius)
            .rounded_br(radius)
            .border_t_1()
            .border_color(theme.line)
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .child(self.layer_tabs(cx))
            .child(self.other_layers(cx))
            .child(self.board_view_button(cx));
        Some(strip.into_any_element())
    }

    /// A tab for each copper layer, from the top, which scrolls when there are more than fit.
    fn layer_tabs(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (theme, design) = (&self.theme, &self.design);
        let tabs = design.facts.copper.iter().enumerate().map(|(i, l)| {
            let on = i == self.board_shows.layer;
            let seen = self.board_shows.seen.get(i).copied().unwrap_or(true);
            let name = design.layer_name(*l).to_owned();
            press(("layer", i), name.clone(), theme)
                .aria_selected(on)
                .flex_none()
                .h(px(26.))
                .px(px(9.))
                .gap(px(6.))
                .rounded(px(6.))
                .text_color(if on { theme.ink } else { theme.ink2 })
                .when(on, |s| s.bg(theme.thumb))
                .when(!seen, |s| s.opacity(0.45))
                .child(swatch(self.layer_colour(i)))
                .child(name)
                .tooltip(tip(theme, design.facts.role[i].clone(), String::new()))
                .on_click(cx.listener(move |this, _, _, cx| this.set_layer(i, cx)))
        });
        div()
            .id("layertabs")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_x_scroll()
            .children(tabs)
    }

    /// Whether the layers other than the one being worked on are drawn, dimmed or left out.
    fn other_layers(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let others = [OtherLayers::Show, OtherLayers::Dim, OtherLayers::Hide];
        let on = others.iter().position(|o| *o == self.board_shows.others);
        let keys = ["lall", "ldim", "lonly"].map(|k| self.keys.text(k));
        let about = ["Draw every layer", "Dim the other layers", "Draw only this layer"];
        let list = ["All", "Dim", "Only"].into_iter().zip(about.into_iter().zip(keys));
        let list = list.map(|(n, (about, key))| {
            let mut c = choice(n);
            c.tip = Some((about.into(), key));
            c
        });
        seg(
            "others",
            Seg::Plain,
            list.collect(),
            on,
            &self.theme,
            cx,
            move |this, i, _, cx| {
                this.board_shows.others = others[i];
                cx.notify();
            },
        )
        .flex_none()
        .aria_label("Other layers")
    }

    /// Opens the choice of what the board shows.
    fn board_view_button(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        let view = quiet("view", "View", false, theme).flex_none().tooltip(tip(
            theme,
            "What the board shows",
            self.keys.text("viewopts"),
        ));
        opens(view, cx, |this, at, window, cx| {
            this.open_popover(Popover::View, Some(at), window, cx);
        })
    }
}
