//! The tabs of the tables, and the filter over them.

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::{Panel, TableTab},
    panels::tables::columns::TABS,
    widgets::{field, follows, glide, icon_button, icons, press, quiet, tip, underline},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn tables_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let tab = self.settings.layout.dock;
        let on = TABS.iter().position(|x| Some(x.0) == tab);
        let tabs = glide("docktabs", on, underline(&theme))
            .role(Role::TabList)
            .aria_label("Tables")
            .flex()
            .flex_none()
            .h_full()
            .children(TABS.iter().enumerate().map(|(i, (d, name))| {
                let (d, over) = (*d, theme.ink);
                press(i, *name, &theme)
                    .role(Role::Tab)
                    .aria_selected(on == Some(i))
                    .h_full()
                    .px(px(10.))
                    .text_color(if on == Some(i) { theme.ink } else { theme.ink3 })
                    .when(on == Some(i), |s| s.font_weight(FontWeight::MEDIUM))
                    .hover(move |s| s.text_color(over))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, window, cx| this.show_table(d, window, cx)))
            }));
        let scroll = self.scroll("docktabs");
        let mut out = vec![
            follows(
                div().id("tabscroll").flex_1().min_w_0().h_full().overflow_x_scroll(),
                &scroll,
                tabs,
            )
            .into_any_element(),
        ];
        let table = tab.is_some_and(|d| !self.table(&self.design, d).columns().is_empty());
        if table {
            out.push(
                field(&self.inputs.tables, &theme, window, cx)
                    .w(px(120.))
                    .flex_none()
                    .into_any_element(),
            );
        }
        if tab == Some(TableTab::Parts) {
            out.push(
                quiet("group", "Group", self.tables.grouped, &theme)
                    .aria_toggled(if self.tables.grouped {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .tooltip(tip(&theme, "One row for each value and footprint", String::new()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tables.grouped = !this.tables.grouped;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    pub(crate) fn tables_close_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("closedock", "Close tables", icons::CLOSE, true, &self.theme)
            .opacity(0.55)
            .group_hover("panel", |s| s.opacity(1.))
            .on_click(cx.listener(|this, _, _, cx| this.change_layout(cx, |l| l.show(Panel::Tables, false))))
    }
}
