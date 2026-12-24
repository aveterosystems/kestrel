//! The tabs of the tables, and what is beside them: which checks, the filter, and what the rows are.

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    checks::Set,
    layout::{Panel, TableTab},
    panels::tables::{TablesPanel, columns::TABS},
    widgets::{Seg, choice, field, follows, glide, icon_button, icons, press, quiet, seg, tip, underline},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn tables_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let tab = self.settings.layout.dock;
        let set = tab.and_then(Set::of);
        // Both sets of checks are behind the one tab.
        let shown = set.map_or(tab, |_| Some(TableTab::Drc));
        let on = TABS.iter().position(|x| Some(x.0) == shown);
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let tab = Set::of(d).map_or(d, |_| this.checks_tab());
                        this.show_table(tab, window, cx);
                    }))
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
        out.extend(set.and_then(|set| self.set_switch(set, cx)));
        if tab.is_some() {
            out.push(
                field(&self.inputs.tables, &theme, window, cx)
                    .w(px(120.))
                    .flex_none()
                    .into_any_element(),
            );
        }
        match tab {
            Some(TableTab::Nets) if self.design.has_board => {
                let on = self.tables.to_route;
                let about = "Only nets with connections left to route";
                out.push(self.row_switch("toroute", "To route", about, on, |t| t.to_route = !t.to_route, cx));
            }
            Some(TableTab::Parts) => {
                let on = self.tables.grouped;
                let about = "One row for each value and footprint";
                out.push(self.row_switch("group", "Group", about, on, |t| t.grouped = !t.grouped, cx));
            }
            Some(TableTab::Drc | TableTab::Erc) => {
                let on = self.tables.by_kind;
                let about = "Findings of one kind under one heading";
                out.push(self.row_switch("bykind", "Group", about, on, |t| t.by_kind = !t.by_kind, cx));
            }
            _ => {}
        }
        if let Some(set) = set {
            out.extend(self.checks_head(set, cx));
        }
        out
    }

    /// Whether the checks of the board or those of the schematic are listed, for a design with both.
    fn set_switch(&self, set: Set, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !Set::ALL.into_iter().all(|set| self.can_check(set)) {
            return None;
        }
        let names = [("Board", Set::Board), ("Schematic", Set::Schematic)].map(|(name, set)| {
            let found = self.checks.of(set).findings.as_ref();
            choice(found.map_or(name.to_owned(), |found| format!("{name} {}", found.open())))
        });
        let pick = |this: &mut Self, at: usize, window: &mut Window, cx: &mut Context<Self>| {
            this.show_table(Set::ALL[at].tab(), window, cx);
        };
        let switch = seg(
            "sets",
            Seg::Plain,
            names.into(),
            Some(set as usize),
            &self.theme,
            cx,
            pick,
        );
        Some(switch.aria_label("What was checked").into_any_element())
    }

    /// A button that turns something about the rows on and off.
    fn row_switch(
        &self,
        id: &'static str,
        name: &'static str,
        about: &'static str,
        on: bool,
        turn: fn(&mut TablesPanel),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        quiet(id, name, on, &self.theme)
            .flex_none()
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .tooltip(tip(&self.theme, about, String::new()))
            .on_click(cx.listener(move |this, _, _, cx| {
                turn(&mut this.tables);
                cx.notify();
            }))
            .into_any_element()
    }

    pub(crate) fn tables_close_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("closedock", "Close tables", icons::CLOSE, true, &self.theme)
            .opacity(0.55)
            .group_hover("panel", |s| s.opacity(1.))
            .on_click(cx.listener(|this, _, _, cx| this.change_layout(cx, |l| l.show(Panel::Tables, false))))
    }
}
