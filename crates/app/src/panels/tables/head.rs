//! What is over the rows of a table: which checks, the filter, and what the rows are.

use gpui::{AnyElement, Context, IntoElement, Styled, Window, prelude::*, px};

use crate::{
    checks::Set,
    layout::{Panel, StripButton, TableTab},
    panels::tables::{
        TablesPanel,
        columns::{LISTED, tab_of},
    },
    widgets::{Seg, choice, field, quiet, seg, tip},
    workspace::Workspace,
};

impl Workspace {
    /// Shows the table of a button at the edge, or closes the tables if it is on show. Of the checks it is those of the
    /// drawing that is worked on, and of the lists the one looked at last.
    pub(crate) fn toggle_table(&mut self, tab: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.layout.is_lit(StripButton::Table(tab)) {
            return self.change_layout(cx, |l| l.close(Panel::Tables));
        }
        let tab = match tab {
            TableTab::Drc => self.checks_tab(),
            TableTab::Nets => self.tables.listed,
            tab => tab,
        };
        self.show_table(tab, window, cx);
    }

    /// What the rows of the table on show are, and the filter over them, on a line under the tabs.
    pub(crate) fn tables_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let tab = self.settings.layout.dock;
        if tab == Some(TableTab::Parts) && self.tables.grouped {
            self.list_parts();
            self.find_missing_datasheets();
        }
        let set = tab.and_then(Set::of);
        let mut out = vec![];
        if let Some(tab) = tab.filter(|tab| tab_of(*tab) == TableTab::Drc) {
            self.follow_layout_needs(cx);
            out.extend(self.checks_switch(tab, cx));
        }
        out.extend(
            tab.filter(|t| tab_of(*t) == TableTab::Nets)
                .map(|t| self.list_switch(t, cx)),
        );
        if tab.is_some() {
            out.push(
                field(&self.inputs.tables, &theme, window, cx)
                    .flex_1()
                    .min_w(px(60.))
                    .max_w(px(240.))
                    .into_any_element(),
            );
        }
        match tab {
            Some(TableTab::Nets) => out.extend(self.only_chip(cx)),
            Some(TableTab::Parts) => {
                let on = self.tables.grouped;
                let about = "Group identical parts";
                out.push(self.row_switch("group", "Group", about, on, |t| t.grouped = !t.grouped, cx));
                if on {
                    out.extend(self.progress_note());
                    out.extend(self.doubts_button(cx));
                    out.extend(self.missing_datasheets_button(cx));
                    out.push(self.columns_button(cx));
                }
                if self.design.has_board {
                    let build = if self.assembly.is_some() {
                        "End hand assembly"
                    } else {
                        "Hand assembly"
                    };
                    out.push(
                        self.command_button("assemble", build, cx)
                            .flex_none()
                            .into_any_element(),
                    );
                }
            }
            Some(TableTab::Changes) => out.extend(self.comparison_head(cx)),
            Some(TableTab::Needs) => out.extend(self.layout_needs_head(cx)),
            Some(TableTab::Drc | TableTab::Erc) => {
                let on = self.tables.by_kind;
                let about = "Group by rule";
                out.push(self.row_switch("bykind", "Group", about, on, |t| t.by_kind = !t.by_kind, cx));
            }
            _ => {}
        }
        if let Some(set) = set {
            out.extend(self.checks_head(set, cx));
        }
        out
    }

    /// Whether the checks of the board, those of the schematic, the layout needs or what looks unfinished is listed, as
    /// far as the design has them.
    fn checks_switch(&self, tab: TableTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        let of = |name: &str, count: Option<usize>| count.map_or(name.to_owned(), |count| format!("{name} {count}"));
        let sets = Set::ALL.into_iter().filter(|set| self.can_check(*set)).map(|set| {
            let name = ["Board", "Schematic"][set as usize];
            let open = self.checks.of(set).findings.as_ref().map(|found| found.open());
            (set.tab(), of(name, open))
        });
        let has_board = self.can_check(Set::Board) || matches!(tab, TableTab::Needs | TableTab::Finish);
        let of_layout = has_board.then(|| {
            let unfinished = self.layout_needs.unfinished.as_ref().map(|list| list.len());
            [
                (TableTab::Needs, of("Layout needs", self.missed_layout_needs())),
                (TableTab::Finish, of("Finish", unfinished)),
            ]
        });
        let (tabs, names): (Vec<_>, Vec<_>) = sets.chain(of_layout.into_iter().flatten()).unzip();
        if tabs.len() < 2 {
            return None;
        }
        let on = tabs.iter().position(|other| *other == tab);
        let names = names.into_iter().map(choice).collect();
        let pick = move |this: &mut Self, at: usize, window: &mut Window, cx: &mut Context<Self>| {
            this.show_table(tabs[at], window, cx);
        };
        let switch = seg("sets", Seg::Plain, names, on, &self.theme, cx, pick);
        Some(switch.aria_label("Check summary").into_any_element())
    }

    /// What kind of thing the list holds.
    fn list_switch(&self, listed: TableTab, cx: &mut Context<Self>) -> AnyElement {
        let names = LISTED.map(|(_, name)| choice(name));
        let pick = |this: &mut Self, at: usize, window: &mut Window, cx: &mut Context<Self>| {
            this.show_table(LISTED[at].0, window, cx);
        };
        let on = LISTED.iter().position(|l| l.0 == listed);
        seg("listed", Seg::Plain, names.into(), on, &self.theme, cx, pick)
            .aria_label("Filter list")
            .into_any_element()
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
}
