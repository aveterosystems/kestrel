//! The top of a panel: its name or tabs, and what can be done to it.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Stateful, Styled,
    Window, div, prelude::*, px,
};

use crate::{
    layout::{Panel, Rect, arrange::HEAD, panel_id},
    widgets::{icon_button, icons, marked, opens, press, tab, tab_row, tip},
    workspace::{Drag, Workspace},
};

impl Workspace {
    fn header_bar(&self, panel: Panel, line: bool, cx: &mut Context<Self>) -> Stateful<Div> {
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
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(panel, e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let at = Rect::new(e.position.x.into(), f32::from(e.position.y) - 4., 0., 0.);
                    this.panel_menu(panel, at, window, cx);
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

    /// Folds a panel to its header, or opens it again. It has the same place in every header.
    fn fold_button(&self, panel: Panel, folded: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (what, body) = if folded {
            ("Open", icons::CARET_SHUT)
        } else {
            ("Fold", icons::CARET)
        };
        icon_button(
            ("fold", panel as usize),
            format!("{what} {}", panel.title()),
            body,
            true,
            &self.theme,
        )
        .debug_selector(move || format!("fold {}", panel_id(panel)))
        .aria_expanded(!folded)
        .opacity(if folded { 1. } else { 0.55 })
        .group_hover("panel", |s| s.opacity(1.))
        .tooltip(tip(&self.theme, what, String::new()))
        .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.toggle_fold(panel))))
    }

    /// The tabs of panels that share a place.
    pub(super) fn tab_strip(
        &mut self,
        panel: Panel,
        tabs: &[Panel],
        folded: bool,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let on = tabs.iter().position(|x| *x == panel);
        let list = tab_row(("strip", tabs[0] as usize), on, &theme)
            .aria_label("Panels")
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .children(tabs.iter().map(|&x| {
                tab(panel_id(x), x.title(), x == panel, &theme)
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(x, e, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if x == panel {
                            return;
                        }
                        this.settings.layout.bring_up(x);
                        this.save_settings_soon(cx);
                        cx.notify();
                    }))
            }));
        self.header_bar(panel, !folded, cx)
            .child(list)
            .child(self.fold_button(panel, folded, cx))
            .child(self.panel_menu_button(panel, cx))
            .into_any_element()
    }

    pub(super) fn panel_header(
        &mut self,
        panel: Panel,
        tabbed: bool,
        folded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let mut bar = self.header_bar(panel, !folded, cx);
        match panel {
            Panel::Browse if !folded => bar = bar.child(self.browse_tabs(cx)),
            Panel::Tables => {
                bar = bar.gap(px(5.)).child(self.tables_tabs(cx));
            }
            _ => {
                let title = panel.title();
                bar = bar.child(
                    press("title", title, &theme)
                        .aria_expanded(!folded)
                        .h(px(26.))
                        .px(px(8.))
                        .gap(px(4.))
                        .rounded(px(6.))
                        .cursor_grab()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title)
                        .on_click(cx.listener(move |this, _, _, cx| this.change_layout(cx, |l| l.toggle_fold(panel)))),
                );
                let short = if folded {
                    self.panel_in_short(panel)
                } else {
                    String::new()
                };
                bar = bar.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_right()
                        .pr(px(4.))
                        .text_color(theme.ink3)
                        .child(marked(short)),
                );
            }
        }
        if !tabbed {
            if panel != Panel::Tables {
                bar = bar.child(self.fold_button(panel, folded, cx));
            }
            bar = bar.child(self.panel_menu_button(panel, cx));
        }
        if panel == Panel::Tables {
            bar = bar.child(self.tables_close_button(cx));
        }
        bar.into_any_element()
    }
}
