//! The top of a panel: its name or tabs, and what can be done to it.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, Stateful,
    Styled, Window, div, prelude::*, px,
};

use crate::{
    layout::{Panel, Rect, arrange::HEAD, panel_id},
    panels::section::caret,
    widgets::{glide, icon_button, icons, opens, plate, press, tip},
    workspace::{Drag, View, Workspace},
};

impl Workspace {
    fn header_bar(&self, p: Panel, line: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("head")
            .group("head")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(HEAD))
            .pl(px(5.))
            .pr(px(6.))
            .when(line, |s| s.border_b_1().border_color(self.theme.line))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(p, e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let at = Rect::new(e.position.x.into(), f32::from(e.position.y) - 4., 0., 0.);
                    this.panel_menu(p, at, window, cx);
                }),
            )
    }

    fn grab_panel(&mut self, panel: Panel, e: &MouseDownEvent, cx: &mut Context<Self>) {
        self.drag = Some(Drag::Panel {
            panel,
            from: e.position,
            at: None,
            drop: None,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn panel_menu_button(&self, p: Panel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.theme;
        let button = icon_button(
            ("dots", p as usize),
            format!("{} panel options", p.title()),
            icons::DOTS,
            true,
            t,
        );
        opens(button, cx, move |this, at, window, cx| {
            this.panel_menu(p, at, window, cx)
        })
        .opacity(0.55)
        .group_hover("panel", |s| s.opacity(1.))
        .tooltip(tip(t, "Panel options", String::new()))
    }

    /// The tabs of panels that share a place.
    pub(super) fn tab_strip(
        &mut self,
        p: Panel,
        tabs: &[Panel],
        folded: bool,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme.clone();
        let on = tabs.iter().position(|x| *x == p);
        let list = glide(("strip", tabs[0] as usize), on, plate(&t, t.thumb, 6., true))
            .role(Role::TabList)
            .aria_label("Panels")
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap(px(2.))
            .p(px(1.))
            .children(tabs.iter().map(|&x| {
                let over = t.ink;
                press(panel_id(x), x.title(), &t)
                    .role(Role::Tab)
                    .aria_selected(x == p)
                    .h(px(23.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .cursor_grab()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if x == p { t.ink } else { t.ink3 })
                    .hover(move |s| s.text_color(over))
                    .child(x.title())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(x, e, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if x == p {
                            return;
                        }
                        this.settings.layout.bring_up(x);
                        this.save_settings_soon(cx);
                        cx.notify();
                    }))
            }));
        self.header_bar(p, !folded, cx)
            .child(list)
            .child(self.panel_menu_button(p, cx))
            .into_any_element()
    }

    pub(super) fn panel_header(
        &mut self,
        p: Panel,
        tabbed: bool,
        folded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme.clone();
        let mut bar = self.header_bar(p, !folded, cx);
        match p {
            Panel::Browse => bar = bar.child(self.browse_tabs(cx)),
            Panel::Tables => {
                bar = bar.gap(px(5.)).children(self.tables_head(window, cx));
            }
            _ => {
                let schematic = p == Panel::Layers && self.view == View::Schematic;
                let title = if schematic { "Sheets" } else { p.title() };
                bar = bar.child(
                    press("title", title, &t)
                        .aria_expanded(!folded)
                        .h(px(26.))
                        .px(px(8.))
                        .gap(px(4.))
                        .rounded(px(6.))
                        .cursor_grab()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title)
                        .child(caret(("fold", p as usize).into(), folded, "head", &t, window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.toggle_fold(p)))),
                );
                bar = bar.child(div().flex_1());
            }
        }
        if !tabbed {
            bar = bar.child(self.panel_menu_button(p, cx));
        }
        if p == Panel::Tables {
            bar = bar.child(self.tables_close_button(cx));
        }
        bar.into_any_element()
    }
}
