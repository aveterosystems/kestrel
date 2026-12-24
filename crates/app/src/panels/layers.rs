//! The layers panel: the layer being worked on, which can be seen, and what happens to the others.

use ecad_model::StackKind;
use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, ElementId, FontWeight, Hsla, IntoElement, MouseButton, ParentElement,
    Role, SharedString, Stateful, Styled, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{
    drawings::shows::OtherLayers,
    layout::Panel,
    overlays::Popover,
    panels::section::scroller,
    theme::{Theme, hex},
    widgets::{Seg, choice, glide, icon, icons, ms, opens, press, quiet, seg, tip, wash},
    workspace::{View, Workspace},
};

/// A layer held down shows alone until it is let go.
pub(crate) struct SoloLayer {
    was: Option<Vec<bool>>,
    _timer: gpui::Task<()>,
}

impl Workspace {
    pub(super) fn layers_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let scroll = self.scroll("layers");
        if self.view == View::Schematic {
            let rows = self.sheet_rows(cx);
            let body = self.measure_panel(Panel::Layers, div().flex().flex_col().px(px(6.)).children(rows), cx);
            return scroller("sheets", &scroll, body).into_any_element();
        }
        let body = div()
            .flex()
            .flex_col()
            .child(self.other_layers(cx))
            .child(self.copper_layers(cx))
            .child(self.extra_layers(cx));
        let body = self.measure_panel(Panel::Layers, body, cx);
        scroller("layers", &scroll, body).into_any_element()
    }

    /// What happens to the layers that are not being worked on.
    fn other_layers(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let others = [OtherLayers::Show, OtherLayers::Dim, OtherLayers::Hide];
        let on = others.iter().position(|o| *o == self.board_shows.others);
        let keys = self.keys.text("others");
        let list = [
            ("All", "Show every layer"),
            ("Dim", "Dim the other layers"),
            ("Only", "Show only the layer you are on"),
        ];
        let list = list.map(|(name, about)| {
            let mut c = choice(name);
            c.tip = Some((about.into(), keys.clone()));
            c
        });
        let view =
            quiet("view", "View", false, theme).tooltip(tip(theme, "What the board shows", self.keys.text("viewopts")));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .pb(px(8.))
            .child(
                seg(
                    "others",
                    Seg::Wide,
                    list.into(),
                    on,
                    theme,
                    cx,
                    move |this, i, _, cx| {
                        this.board_shows.others = others[i];
                        cx.notify();
                    },
                )
                .aria_label("Other layers")
                .flex_1(),
            )
            .child(opens(view, cx, |this, at, window, cx| {
                this.open_popover(Popover::View, Some(at), window, cx);
            }))
    }

    /// The copper in the order of the stack, with what lies between.
    fn copper_layers(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let design = &self.design;
        let stack: Vec<_> = design
            .board
            .stackup
            .iter()
            .filter(|s| matches!(s.kind, StackKind::Copper(_) | StackKind::Core | StackKind::Prepreg))
            .collect();
        // A file with no stackup still lists its copper.
        let kinds: Vec<StackKind> = if stack.iter().any(|s| matches!(s.kind, StackKind::Copper(_))) {
            stack.iter().map(|s| s.kind).collect()
        } else {
            design.facts.copper.iter().map(|l| StackKind::Copper(*l)).collect()
        };
        let mine = design.facts.copper.get(self.board_shows.layer).copied();
        let on = kinds.iter().position(|k| Some(*k) == mine.map(StackKind::Copper));
        let last = kinds.len().saturating_sub(1);
        let pick = theme.pick;
        let rows: Vec<_> = kinds
            .into_iter()
            .enumerate()
            .map(|(k, kind)| match kind {
                StackKind::Copper(l) => {
                    let i = design.copper_at(l).unwrap_or(0);
                    self.layer_row(i, k == 0, k == last, cx).into_any_element()
                }
                _ => {
                    let core = kind == StackKind::Core;
                    let mix = theme.panel.blend(hex(0xb9a36c).opacity(if core { 0.2 } else { 0.34 }));
                    div()
                        .h(px(if core { 6. } else { 3. }))
                        .child(stripe(mix, theme.panel, 1., [0., 0.]).h_full())
                        .into_any_element()
                }
            })
            .collect();
        glide("stack", on, move |b, window| {
            let r = Bounds::new(
                point(b.left() + px(32.), b.top()),
                size(b.size.width - px(58.), b.size.height),
            );
            window.paint_quad(fill(r, pick).corner_radii(px(7.)));
        })
        .role(Role::ListBox)
        .aria_label("Copper layers")
        .pl(px(10.))
        .pr(px(6.))
        .children(rows)
    }

    /// What is printed, masked and pasted on the side in view.
    fn extra_layers(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let side = if self.board_shows.flipped { "Bottom" } else { "Top" };
        let extras = [
            ("silk", "Silkscreen", theme.silk, ""),
            ("courtyard", "Courtyards", theme.ink3, ""),
            ("fab", "Part outlines", theme.ink3, ""),
            ("mask", "Mask openings", hex(0xa066d3), side),
            ("paste", "Paste stencil", hex(0x9aa4ad), side),
        ];
        div()
            .pt(px(6.))
            .pl(px(10.))
            .pr(px(6.))
            .children(extras.map(|(id, name, colour, side)| {
                let on = self.board_shows.extras.contains(id);
                let bar = div().w(px(26.)).flex_none().px(px(3.)).child(
                    div()
                        .h(px(4.))
                        .rounded(px(3.))
                        .bg(colour)
                        .when(!on, |s| s.opacity(0.22)),
                );
                let show = cx.listener(move |this, _: &ClickEvent, _, cx| this.show_extra(id, cx));
                let eye = cx.listener(move |this, _: &ClickEvent, _, cx| this.show_extra(id, cx));
                div()
                    .flex()
                    .items_center()
                    .h(px(self.row_height() - 1.))
                    .child(bar)
                    .child(
                        layer_name(id, name, side, false, theme)
                            .text_color(if on { theme.ink2 } else { theme.ink3 })
                            .on_click(show),
                    )
                    .child(self.layer_eye((id, 0usize).into(), name, on).on_click(eye))
            }))
    }

    fn layer_eye(&self, id: ElementId, name: &str, on: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let over = theme.ink;
        press(id, format!("Show {name}"), theme)
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .w(px(26.))
            .h_full()
            .justify_center()
            .rounded(px(6.))
            .text_color(theme.ink3)
            .hover(move |s| s.text_color(over))
            .child(icon(if on { icons::EYE } else { icons::EYE_OFF }))
    }

    fn layer_row(&self, i: usize, first: bool, last: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let design = &self.design;
        let name = design.layer_name(design.facts.copper[i]).to_owned();
        let seen = self.board_shows.seen.get(i).copied().unwrap_or(true);
        let on = i == self.board_shows.layer;
        let round = [if first { 6. } else { 0. }, if last { 6. } else { 0. }];
        div()
            .flex()
            .h(px(self.row_height() - 1.))
            .child(stripe(self.layer_colour(i), theme.panel, if seen { 1. } else { 0.22 }, round).h_full())
            .child(
                layer_name(("layer", i), name.clone(), design.facts.role[i].clone(), on, theme)
                    .role(Role::ListBoxOption)
                    .aria_selected(on)
                    .text_color(match (on, seen) {
                        (true, _) => theme.pick_ink,
                        (_, true) => theme.ink,
                        _ => theme.ink3,
                    })
                    .when(on, |s| s.font_weight(FontWeight::MEDIUM))
                    .tooltip(tip(theme, "Click to work on it. Hold to see it alone.", String::new()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.hold_layer(i, cx)),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.release_layer(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.release_layer(cx)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_layer(i, cx))),
            )
            .child(
                self.layer_eye(("eye", i).into(), &name, seen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.board_shows.seen.get_mut(i) {
                            *s = !*s;
                        }
                        cx.notify();
                    })),
            )
    }

    fn hold_layer(&mut self, i: usize, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(350)).await;
            let _ = this.update(cx, |this, cx| {
                let alone = (0..this.board_shows.seen.len()).map(|k| k == i).collect();
                let was = std::mem::replace(&mut this.board_shows.seen, alone);
                if let Some(s) = &mut this.solo {
                    s.was = Some(was);
                }
                cx.notify();
            });
        });
        self.solo = Some(SoloLayer {
            was: None,
            _timer: timer,
        });
    }

    fn release_layer(&mut self, cx: &mut Context<Self>) {
        if let Some(was) = self.solo.take().and_then(|s| s.was) {
            self.board_shows.seen = was;
            cx.notify();
        }
    }
}

/// A layer's name with what it is for, as the button that picks it.
fn layer_name(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    about: impl Into<SharedString>,
    on: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let (name, about) = (name.into(), about.into());
    press(id, name.clone(), theme)
        .flex_1()
        .min_w_0()
        .h_full()
        .ml(px(6.))
        .px(px(9.))
        .gap(px(8.))
        .justify_between()
        .rounded(px(7.))
        .hover(|s| s)
        .when(!on, |s| s.child(wash(theme.raised, 7.)))
        .child(div().relative().child(name))
        .child(
            div()
                .relative()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .font_weight(FontWeight::NORMAL)
                .text_color(if on { theme.pick_ink } else { theme.ink3 })
                .child(about),
        )
}

/// A slice of the board seen from the side, with a plated hole running down through it.
fn stripe(colour: Hsla, back: Hsla, opacity: f32, round: [f32; 2]) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let corners = gpui::Corners {
                top_left: px(round[0]),
                top_right: px(round[0]),
                bottom_left: px(round[1]),
                bottom_right: px(round[1]),
            };
            window.paint_quad(fill(b, colour.opacity(opacity)).corner_radii(corners));
            let mut wall = |x: f32, w: f32, c: Hsla| {
                let r = Bounds::new(b.origin + point(px(x), px(0.)), size(px(w), b.size.height));
                window.paint_quad(fill(r, c));
            };
            wall(9., 8., back);
            wall(9., 1.5, hex(0xd9a640).opacity(opacity));
            wall(15.5, 1.5, hex(0xd9a640).opacity(opacity));
        },
    )
    .w(px(26.))
    .flex_none()
}
