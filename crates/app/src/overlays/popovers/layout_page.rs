//! Layouts to choose from, saved layouts, and which panels show.

use gpui::{AnyElement, Bounds, Context, IntoElement, Styled, Window, canvas, div, fill, point, prelude::*, px, size};

use crate::{
    layout::{BUILT_IN, Layout, Panel, built_in, panel_id},
    widgets::{Seg, choice, heading, press, seg, tick, wash},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn layout_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let mut out = self.layouts_to_choose(window, cx);
        let apart = self.settings.by_view.is_some();
        out.push(
            tick("apart", "Separate layout per view", apart, &theme)
                .mt(px(6.))
                .on_click(cx.listener(move |this, _, _, cx| this.arrange_views_apart(!apart, cx)))
                .into_any_element(),
        );
        out.push(heading("Panels").into_any_element());
        out.extend(self.panel_ticks(cx).into_iter().map(|(_, tick)| tick));
        let makes_room = !self.settings.layout.crowded;
        out.push(
            tick("room", "Close panels to make room", makes_room, &theme)
                .mt(px(6.))
                .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.crowded = makes_room)))
                .into_any_element(),
        );
        out.push(heading("Two drawings").into_any_element());
        out.push(
            seg(
                "stack",
                Seg::Wide,
                vec![choice("Side by side"), choice("Stacked")],
                Some(usize::from(self.settings.layout.stack)),
                &theme,
                cx,
                |this, i, _, cx| this.change_layout(cx, |l| l.stack = i == 1),
            )
            .into_any_element(),
        );
        out.push(heading("Rows").into_any_element());
        out.push(
            seg(
                "compact",
                Seg::Wide,
                vec![choice("Comfortable"), choice("Compact")],
                Some(usize::from(self.settings.layout.compact)),
                &theme,
                cx,
                |this, i, _, cx| this.change_layout(cx, |l| l.compact = i == 1),
            )
            .into_any_element(),
        );
        out.push(
            div()
                .mt(px(12.))
                .text_color(theme.ink3)
                .child(
                    "Click a button at the edge to open or close its panel. Drag the button or the panel's header to \
                        move it. Drop it on another header to make tabs. Drag a gap to resize, double-click to reset.",
                )
                .into_any_element(),
        );
        out
    }
    /// A switch for the button of each panel. Those of the tables are on the page about tables.
    pub(crate) fn panel_ticks(&self, cx: &mut Context<Self>) -> Vec<(&'static str, AnyElement)> {
        let is_there = |p: &Panel| *p != Panel::Tables && (*p != Panel::Assistant || self.settings.assistant);
        let tick = |p: Panel| {
            let on = self.settings.layout.is_on(p);
            let tick = tick(panel_id(p), p.title(), on, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.show(p, !l.is_on(p)))));
            (p.title(), tick.into_any_element())
        };
        Panel::ALL.into_iter().filter(is_there).map(tick).collect()
    }

    /// The layouts that come with the program, and those of the user.
    pub(crate) fn layouts_to_choose(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let mut out = vec![];
        let over = theme.ink;
        out.push(
            div()
                .flex()
                .gap(px(6.))
                .children(BUILT_IN.map(|name| {
                    press(name, format!("{name} layout"), theme)
                        .flex_1()
                        .flex_col()
                        .pt(px(5.))
                        .pb(px(4.))
                        .rounded(px(7.))
                        .text_size(px(11.5))
                        .text_color(theme.ink2)
                        .hover(move |s| s.text_color(over))
                        .child(wash(theme.raised, 7.))
                        .child(thumbnail(&built_in(name), theme.line, theme.ink3))
                        .child(div().relative().child(name))
                        .on_click(cx.listener(move |this, _, _, cx| this.use_layout(built_in(name), cx)))
                }))
                .into_any_element(),
        );
        for (i, name) in self.settings.layouts.keys().cloned().enumerate() {
            let (mine, gone) = (name.clone(), name.clone());
            out.push(self.saved_row(
                i,
                "layout",
                name,
                false,
                cx.listener(move |this, _, _, cx| {
                    if let Some(l) = this.settings.layouts.get(&mine).cloned() {
                        this.use_layout(l, cx);
                    }
                }),
                None,
                cx.listener(move |this, _, _, cx| {
                    this.settings.layouts.remove(&gone);
                    this.save_settings_soon(cx);
                    cx.notify();
                }),
            ));
        }
        let save = cx.listener(|this, _, window, cx| this.save_layout(window, cx));
        out.push(self.save_row(&self.inputs.layout, "Save", save, window, cx));
        out
    }
}

/// A small picture of a layout: the drawings in the middle and the sides round them.
fn thumbnail(layout: &Layout, line: gpui::Hsla, ink: gpui::Hsla) -> impl IntoElement + use<> {
    use crate::layout::Side;
    let on = |s: Side| layout.shows(s);
    let left = if on(Side::Left) { 11. } else { 0. };
    let right = if on(Side::Right) { 13. } else { 0. };
    let foot = if on(Side::Bottom) { 9. } else { 0. };
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let mut put = |x: f32, y: f32, w: f32, h: f32, c| {
                let r = Bounds::new(b.origin + point(px(x), px(y)), size(px(w), px(h)));
                window.paint_quad(fill(r, c).corner_radii(px(1.5)));
            };
            let wide = 48. - left - right;
            put(left, 0., wide, 32. - foot, ink);
            if left > 0. {
                put(0., 0., left - 1.5, 32., line);
            }
            if right > 0. {
                put(48. - right + 1.5, 0., right - 1.5, 32., line);
            }
            if foot > 0. {
                put(left, 33.5 - foot, wide, foot - 1.5, line);
            }
        },
    )
    .w(px(48.))
    .h(px(32.))
    .mb(px(4.))
}
