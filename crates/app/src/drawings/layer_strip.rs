//! The strip under the board: a tab for each copper layer and each printed layer, then how the other layers are
//! drawn and what else the board shows. It is always there while the board is, in the same place, so nothing moves from view to view.

use ecad_model::LayerKind;
use gpui::{
    AnyElement, Context, Div, ElementId, Hsla, IntoElement, MouseButton, ParentElement, Role, SharedString, Stateful,
    Styled, Toggled, div, prelude::*, px,
};

use crate::{
    drawings::shows::{OtherLayers, PRINTED_LAYERS},
    layout::Rect,
    overlays::Popover,
    theme::Theme,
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

    /// A tab for each copper layer from the top, then the printed layers, scrolling when there are more than fit.
    fn layer_tabs(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (theme, design) = (&self.theme, &self.design);
        let copper = design.facts.copper.iter().enumerate().map(|(i, l)| {
            let on = i == self.board_shows.layer;
            let seen = self.board_shows.seen.get(i).copied().unwrap_or(true);
            let about = format!("{}. Right-click to hide, hold to see it alone.", design.facts.role[i]);
            layer_tab(
                ("layer", i),
                design.layer_name(*l).to_owned(),
                self.layer_colour(i),
                on,
                seen,
                theme,
            )
            .tooltip(tip(theme, about, String::new()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.hold_layer(i, cx)),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.release_layer(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.release_layer(cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.set_layer(i, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.board_shows.seen.get_mut(i) {
                        *s = !*s;
                    }
                    cx.notify();
                }),
            )
        });
        let printed = PRINTED_LAYERS.into_iter().map(|(id, name)| {
            let seen = self.board_shows.extras.contains(id);
            let colour = match id {
                "silk" => self.colour_of_kind(LayerKind::Silk),
                "mask" => self.colour_of_kind(LayerKind::Mask),
                "paste" => self.colour_of_kind(LayerKind::Paste),
                _ => theme.ink3,
            };
            // They cannot be worked on, so a click shows or hides them.
            layer_tab(id, name, colour, false, seen, theme)
                .aria_toggled(if seen { Toggled::True } else { Toggled::False })
                .tooltip(tip(theme, "Click to show or hide", String::new()))
                .on_click(cx.listener(move |this, _, _, cx| this.show_extra(id, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| this.show_extra(id, cx)),
                )
        });
        div()
            .id("layertabs")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_x_scroll()
            .children(copper)
            .child(div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(theme.line))
            .children(printed)
    }

    /// Whether the layers other than the one being worked on are drawn, dimmed or left out.
    fn other_layers(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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
    fn board_view_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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

/// One layer's tab: its colour and name, lit while it is worked on and faint while it is hidden.
fn layer_tab(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    colour: Hsla,
    on: bool,
    seen: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let name = name.into();
    press(id, name.clone(), theme)
        .aria_selected(on)
        .flex_none()
        .h(px(26.))
        .px(px(9.))
        .gap(px(6.))
        .rounded(px(6.))
        .text_color(if on { theme.ink } else { theme.ink2 })
        .when(on, |s| s.bg(theme.thumb))
        .when(!seen, |s| s.opacity(0.45))
        .child(swatch(colour))
        .child(name)
}
