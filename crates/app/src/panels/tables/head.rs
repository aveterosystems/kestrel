//! The tabs of the tables, and what is beside them: which checks, the filter, and what the rows are.

use gpui::{AnyElement, Context, IntoElement, MouseButton, Styled, Window, div, prelude::*, px};

use crate::{
    checks::Set,
    layout::{Panel, Part, TableTab},
    overlays::{Page, customises},
    panels::tables::{TablesPanel, columns::TABS},
    widgets::{Seg, choice, field, follows, icon_button, icons, quiet, seg, tabs, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn tables_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let tab = self.settings.layout.dock;
        let set = tab.and_then(Set::of);
        // Both sets of checks are behind the one tab.
        let shown = set.map_or(tab, |_| Some(TableTab::Drc));
        // One that is left out is still there while it is on show.
        let layout = &self.settings.layout;
        let all = TABS.into_iter();
        let all: Vec<_> = all
            .filter(|tab| Some(tab.0) == shown || layout.has(Part::Tables, tab.1))
            .collect();
        let on = all.iter().position(|tab| Some(tab.0) == shown);
        let names: Vec<_> = all.iter().map(|tab| tab.1).collect();
        let pick = move |this: &mut Self, i: usize, window: &mut Window, cx: &mut Context<Self>| {
            let tab = Set::of(all[i].0).map_or(all[i].0, |_| this.checks_tab());
            this.show_table(tab, window, cx);
        };
        let tabs = tabs("docktabs", "Tables", names, on, &theme, cx, pick).flex_none();
        let scroll = self.scroll("docktabs");
        let mut out = vec![
            follows(
                div()
                    .id("tabscroll")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .on_mouse_down(MouseButton::Right, customises(Page::Tables, cx)),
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
