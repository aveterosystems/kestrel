//! The top of a panel: its name or the tabs it shares a place with, and what can be done to it.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Stateful, Styled,
    div, prelude::*, px,
};

use crate::{
    layout::{Panel, Rect, StripButton, arrange::HEAD, panel_id},
    widgets::{icon_button, icons, opens, tab, tab_row, tip},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// The line at the top of a panel, by which it is dragged.
    pub(super) fn panel_header(&self, panel: Panel, tabs: &[Panel], cx: &mut Context<Self>) -> AnyElement {
        let name = self.panel_name(panel);
        let title = match tabs.len() {
            0 | 1 => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .pl(px(8.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name)
                .into_any_element(),
            _ => self.tab_strip(panel, tabs, cx),
        };
        self.header_bar(panel, name, cx)
            .child(title)
            .child(self.panel_menu_button(panel, cx))
            .child(self.close_button(panel, name, cx))
            .into_any_element()
    }

    /// What a panel is called. The tables go by the name of the one on show.
    fn panel_name(&self, panel: Panel) -> &'static str {
        match self.settings.layout.dock.filter(|_| panel == Panel::Tables) {
            Some(table) => StripButton::Table(table).name(),
            None => panel.title(),
        }
    }

    fn header_bar(&self, panel: Panel, name: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("head")
            .debug_selector(|| format!("head {}", panel_id(panel)))
            .group("head")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(HEAD))
            .pl(px(5.))
            .pr(px(6.))
            .border_b_1()
            .border_color(self.theme.line)
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(panel, name, e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let at = Rect::new(e.position.x.into(), f32::from(e.position.y) - 4., 0., 0.);
                    this.panel_menu(panel, at, window, cx);
                }),
            )
    }

    /// Takes hold of a panel by its header, its tab or its button, which `name` is what the pointer carries.
    pub(crate) fn grab_panel(&mut self, panel: Panel, name: &'static str, e: &MouseDownEvent, cx: &mut Context<Self>) {
        self.drag = Some(Drag::Panel {
            panel,
            name,
            from: e.position,
            at: None,
            drop: None,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn panel_menu_button(&self, panel: Panel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let button = icon_button(
            ("dots", panel as usize),
            format!("{} panel options", panel.title()),
            icons::DOTS,
            true,
            theme,
        );
        opens(button, cx, move |this, at, window, cx| {
            this.panel_menu(panel, at, window, cx)
        })
        .opacity(0.55)
        .group_hover("panel", |s| s.opacity(1.))
        .tooltip(tip(theme, "Panel options", String::new()))
    }

    /// Closes a panel to its button at the edge. It has the same place in every header.
    fn close_button(&self, panel: Panel, name: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button(
            ("close", panel as usize),
            format!("Close {name}"),
            icons::MINIMISE,
            true,
            &self.theme,
        )
        .debug_selector(move || format!("close {}", panel_id(panel)))
        .opacity(0.55)
        .group_hover("panel", |s| s.opacity(1.))
        .tooltip(tip(&self.theme, "Close", String::new()))
        .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.close(panel))))
    }

    /// The tabs of panels that share a place.
    fn tab_strip(&self, panel: Panel, tabs: &[Panel], cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let on = tabs.iter().position(|x| *x == panel);
        tab_row(("strip", tabs[0] as usize), on, &theme)
            .aria_label("Panels")
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .children(tabs.iter().map(|&x| {
                let name = self.panel_name(x);
                tab(panel_id(x), name, x == panel, &theme)
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(x, name, e, cx)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if x == panel {
                            return;
                        }
                        if x == Panel::Tables {
                            return this.open_tables(window, cx);
                        }
                        this.settings.layout.show(x, true);
                        this.save_settings_soon(cx);
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }
}
