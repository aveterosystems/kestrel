//! The rows of a table on screen, and choosing one.

use ecad_model::StackKind;
use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, KeyDownEvent, ParentElement, Role, ScrollStrategy, Styled, div,
    prelude::*, px, relative, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    checks::{Set, marks::severity_mark},
    layout::TableTab,
    panels::tables::{cells::Tone, found::is_heading},
    widgets::{marked, press, ring, swatch, wash},
    workspace::{Selection, Workspace},
};

/// Longer tables than this are put in order away from the interface.
pub(super) const LONG: usize = 5000;

impl Workspace {
    pub(crate) fn tables_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let Some(tab) = self.settings.layout.dock else {
            return div().into_any_element();
        };
        let empty = |text: &'static str| div().px(px(14.)).py(px(10.)).text_color(theme.ink2).child(text);
        match tab {
            TableTab::Rules => return self.rules_body(cx),
            TableTab::Drc | TableTab::Erc => {
                let set = Set::of(tab).filter(|set| self.checks.of(*set).findings.is_none());
                if let Some(set) = set {
                    return self.no_findings_yet(set, cx);
                }
            }
            _ => {}
        }
        self.order_rows(tab, cx);
        let columns = self.table(&self.design, tab).columns().len();
        let n = self.tables.rows.len();
        let (all, to_route) = (self.tables.ask(tab).is_empty(), self.table(&self.design, tab).to_route);
        let nothing = if all && (self.tables.task.is_some() || to_route && self.connections.is_none()) {
            "Working…"
        } else if all && to_route {
            "Nothing is left to route."
        } else if all && Set::of(tab).is_some() {
            "Nothing was found."
        } else {
            "No rows match the filter."
        };
        let focus = ring(&theme);
        let list = uniform_list(
            "rows",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.table_row(tab, i, cx)).collect()
            }),
        )
        .track_scroll(&self.tables.scroll)
        .size_full();
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div().id("across").size_full().overflow_x_scroll().child(
                    div()
                        .h_full()
                        .w_full()
                        .min_w(px(if columns > 7 || tab == TableTab::Drc {
                            620.
                        } else {
                            420.
                        }))
                        .px(px(6.))
                        .pb(px(6.))
                        .flex()
                        .flex_col()
                        .child(self.column_titles(tab, cx))
                        .when(n == 0, |s| s.child(empty(nothing)))
                        .child(
                            div()
                                .id("table")
                                .role(Role::Grid)
                                .aria_label("Rows")
                                .track_focus(&self.tables_focus)
                                .tab_index(0)
                                .flex_1()
                                .min_h_0()
                                .rounded(px(8.))
                                .focus_visible(move |s| s.shadow(focus))
                                .on_key_down(cx.listener(move |this, e, _, cx| this.table_key(tab, e, cx)))
                                .child(list),
                        ),
                ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(28.))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .child(Scrollbar::vertical(&self.tables.scroll)),
            )
            .into_any_element();
        match Set::of(tab) {
            Some(set) => self.with_state(set, body, cx),
            None => body,
        }
    }

    /// The titles over the columns, which sort by them.
    fn column_titles(&self, tab: TableTab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let table = self.table(&self.design, tab);
        let sort = self.tables.sorted(tab);
        let columns = table.columns();
        div()
            .id("columns")
            .flex()
            .flex_none()
            .h(px(28.))
            .role(Role::Row)
            .children(columns.iter().enumerate().map(|(i, column)| {
                let mine = sort.filter(|s| s.0 == i);
                let arrow = mine.map_or("", |s| if s.1 { " ↓" } else { " ↑" });
                let over = theme.ink;
                share(column.width).child(
                    press(("column", i), format!("Sort by {}", column.title), theme)
                        .role(Role::ColumnHeader)
                        .w_full()
                        .h(px(28.))
                        .px(px(12.))
                        .when(column.right, |s| s.justify_end())
                        .rounded(px(6.))
                        .text_color(if mine.is_some() { theme.ink } else { theme.ink3 })
                        .hover(move |s| s.text_color(over))
                        .child(div().min_w_0().truncate().child(format!("{}{arrow}", column.title)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let was = this.tables.sorted(tab);
                            let down = was.is_some_and(|w| w.0 == i && !w.1);
                            this.tables.sort.insert(tab, (i, down));
                            cx.notify();
                        })),
                )
            }))
    }

    /// Moves the choice up and down the table.
    fn table_key(&mut self, tab: TableTab, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let rows = &self.tables.rows;
        let at = rows.iter().position(|r| self.table_row_selected(tab, *r as usize));
        // Headings are passed over.
        let down = !matches!(e.keystroke.key.as_str(), "up" | "pageup" | "end");
        let to = step(at, rows.len(), e).and_then(|to| match down {
            true => (to..rows.len()).find(|i| !is_heading(rows[*i])),
            false => (0..=to).rev().find(|i| !is_heading(rows[*i])),
        });
        let Some(to) = to else {
            return;
        };
        cx.stop_propagation();
        self.tables.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        let row = self.tables.rows[to] as usize;
        self.choose_table_row(tab, row, false, cx);
    }

    fn table_row(&self, tab: TableTab, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = *self.tables.rows.get(i)?;
        if is_heading(row) {
            return self.heading_row(tab, row, cx);
        }
        let row = row as usize;
        let theme = &self.theme;
        let table = self.table(&self.design, tab);
        let on = self.table_row_selected(tab, row);
        let cells = table.columns().iter().enumerate().map(|(c, column)| {
            let cell = table.cell(row, c);
            let ink = match cell.tone {
                Tone::Plain => None,
                Tone::Muted => Some(theme.ink3),
                Tone::Bad => Some(theme.err),
            };
            share(column.width)
                .px(px(12.))
                // Under a heading, rows stand in from it.
                .when(c == 0 && table.is_grouped(), |s| s.pl(px(33.)))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(column.right, |s| s.justify_end())
                .when_some(ink, |s, ink| s.text_color(ink))
                .children(cell.mark.map(|severity| severity_mark(severity, theme)))
                .children(cell.swatches.iter().map(|l| swatch(self.colour_of(*l))))
                .child(div().min_w_0().truncate().child(marked(cell.shown().to_owned())))
        });
        Some(
            div()
                .id(row)
                .role(Role::Row)
                .aria_selected(on)
                .relative()
                .w_full()
                .h(px(self.row_height()))
                .flex()
                .items_center()
                .rounded(px(8.))
                .hover(|s| s)
                .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
                .when(!on, |s| s.child(wash(theme.raised, 8.)))
                .children(cells)
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    this.tables_focus.focus(window, cx);
                    let modifiers = e.modifiers();
                    this.choose_table_row(tab, row, modifiers.shift || modifiers.platform || modifiers.control, cx);
                }))
                .into_any_element(),
        )
    }

    fn table_row_selected(&self, tab: TableTab, row: usize) -> bool {
        let facts = &self.design.facts;
        match (tab, &self.selection) {
            (TableTab::Nets, _) => {
                facts.net_list.get(row).copied() == self.selected_net() && self.selected_net().is_some()
            }
            (TableTab::Parts, Selection::Parts(p)) if self.tables.grouped => facts
                .bom
                .get(row)
                .is_some_and(|g| g.parts.iter().all(|x| p.contains(x))),
            (TableTab::Parts, Selection::Parts(p)) => facts.part_list.get(row).is_some_and(|x| p.contains(x)),
            (TableTab::Tracks, Selection::Tracks(t)) => t.contains(&row),
            (TableTab::Vias, Selection::Vias(v)) => v.contains(&row),
            (TableTab::Stack, _) => {
                let at = self.design.board.stackup.get(row).map(|s| s.kind);
                let on = facts.copper.get(self.board_shows.layer).copied().map(StackKind::Copper);
                at.is_some() && at == on
            }
            (TableTab::Drc | TableTab::Erc, _) => {
                let chosen = self.chosen_finding().map(|(chosen, _)| (chosen.set.tab(), chosen.at));
                chosen == Some((tab, row))
            }
            _ => false,
        }
    }

    fn choose_table_row(&mut self, tab: TableTab, row: usize, add: bool, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let facts = &design.facts;
        match tab {
            TableTab::Nets => {
                if let Some(&n) = facts.net_list.get(row) {
                    self.select(Selection::Net(n), false, cx);
                }
            }
            TableTab::Parts if self.tables.grouped => {
                if let Some(g) = facts.bom.get(row) {
                    self.select(Selection::Parts(g.parts.clone()), false, cx);
                }
            }
            TableTab::Parts => match facts.part_list.get(row) {
                Some(&p) if add => self.toggle_part(p, cx),
                Some(&p) => self.select(Selection::Parts(vec![p]), false, cx),
                None => {}
            },
            TableTab::Tracks => {
                if let Some(l) = design.board.tracks.get(row).and_then(|t| design.copper_at(t.layer)) {
                    self.set_layer(l, cx);
                }
                self.select(Selection::Tracks(vec![row]), false, cx);
            }
            TableTab::Vias => self.select(Selection::Vias(vec![row]), false, cx),
            TableTab::Stack => {
                let kind = design.board.stackup.get(row).map(|s| s.kind);
                if let Some(StackKind::Copper(l)) = kind
                    && let Some(i) = design.copper_at(l)
                {
                    self.set_layer(i, cx);
                }
            }
            TableTab::Drc => self.choose_finding(Set::Board, row, cx),
            TableTab::Erc => self.choose_finding(Set::Schematic, row, cx),
            TableTab::Rules => {}
        }
    }
}

/// Where a list goes on this key, or `None` if the key means nothing to it.
pub(crate) fn step(at: Option<usize>, n: usize, e: &KeyDownEvent) -> Option<usize> {
    if n == 0 || e.keystroke.modifiers.modified() {
        return None;
    }
    let last = n - 1;
    Some(match (e.keystroke.key.as_str(), at) {
        ("down" | "up", None) | ("home", _) => 0,
        ("down", Some(i)) => (i + 1).min(last),
        ("up", Some(i)) => i.saturating_sub(1),
        ("pagedown", i) => (i.unwrap_or(0) + 10).min(last),
        ("pageup", i) => i.unwrap_or(0).saturating_sub(10),
        ("end", _) => last,
        _ => return None,
    })
}

fn share(width: Option<f32>) -> Div {
    match width {
        Some(w) => div().flex_none().min_w_0().w(relative(w / 100.)),
        None => div().flex_1().min_w_0(),
    }
}
