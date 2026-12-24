//! The rows of a table on screen, and choosing one.

use gpui::{
    AnyElement, Context, Div, IntoElement, KeyDownEvent, ParentElement, Role, ScrollStrategy, Styled, div, prelude::*,
    px, relative, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    layout::TableTab,
    panels::tables::cells::Tone,
    widgets::{press, ring, swatch, wash},
    workspace::{Selection, Workspace},
};

/// Longer tables than this are put in order away from the interface.
pub(super) const LONG: usize = 5000;

impl Workspace {
    pub fn tables_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let Some(dock) = self.settings.layout.dock else {
            return div().into_any_element();
        };
        let empty = |text: &'static str| div().px(px(14.)).py(px(10.)).text_color(theme.ink2).child(text);
        match dock {
            TableTab::Rules => return self.rules_body(cx),
            TableTab::Drc | TableTab::Erc => {
                return empty("No checks have been run. The checker is not connected yet.").into_any_element();
            }
            _ => {}
        }
        self.order_rows(dock, cx);
        let table = self.table(&self.design, dock);
        let sort = self.tables.sorted(dock);
        let columns = table.columns();
        let n = self.tables.rows.len();
        let head = div()
            .id("columns")
            .flex()
            .flex_none()
            .h(px(28.))
            .role(Role::Row)
            .children(columns.iter().enumerate().map(|(i, c)| {
                let mine = sort.filter(|s| s.0 == i);
                let arrow = mine.map_or("", |s| if s.1 { " ↓" } else { " ↑" });
                let over = theme.ink;
                share(c.width).child(
                    press(("column", i), format!("Sort by {}", c.title), &theme)
                        .role(Role::ColumnHeader)
                        .w_full()
                        .h(px(28.))
                        .px(px(12.))
                        .when(c.right, |s| s.justify_end())
                        .rounded(px(6.))
                        .text_color(if mine.is_some() { theme.ink } else { theme.ink3 })
                        .hover(move |s| s.text_color(over))
                        .child(div().min_w_0().truncate().child(format!("{}{arrow}", c.title)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let was = this.tables.sorted(dock);
                            let down = was.is_some_and(|w| w.0 == i && !w.1);
                            this.tables.sort.insert(dock, (i, down));
                            cx.notify();
                        })),
                )
            }));
        let busy = self.tables.task.is_some() && n == 0 && self.tables.ask(dock).is_empty();
        let focus = ring(&theme);
        let list = uniform_list(
            "rows",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.table_row(dock, i, cx)).collect()
            }),
        )
        .track_scroll(&self.tables.scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div().id("across").size_full().overflow_x_scroll().child(
                    div()
                        .h_full()
                        .w_full()
                        .min_w(px(if columns.len() > 7 { 620. } else { 420. }))
                        .px(px(6.))
                        .pb(px(6.))
                        .flex()
                        .flex_col()
                        .child(head)
                        .when(n == 0, |s| {
                            s.child(empty(if busy {
                                "Working…"
                            } else {
                                "No rows match the filter."
                            }))
                        })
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
                                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                                    let n = this.tables.rows.len();
                                    let at = this
                                        .tables
                                        .rows
                                        .iter()
                                        .position(|r| this.table_row_selected(dock, *r as usize));
                                    let Some(to) = step(at, n, e) else { return };
                                    cx.stop_propagation();
                                    this.tables.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                                    let row = this.tables.rows[to] as usize;
                                    this.choose_table_row(dock, row, false, cx);
                                }))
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
            .into_any_element()
    }

    fn table_row(&self, dock: TableTab, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = *self.tables.rows.get(i)? as usize;
        let theme = &self.theme;
        let table = self.table(&self.design, dock);
        let on = self.table_row_selected(dock, row);
        let cells = table.columns().iter().enumerate().map(|(c, column)| {
            let cell = table.cell(row, c);
            let ink = match cell.tone {
                Tone::Plain => None,
                Tone::Muted => Some(theme.ink3),
                Tone::Bad => Some(theme.err),
            };
            share(column.width)
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(column.right, |s| s.justify_end())
                .when_some(ink, |s, ink| s.text_color(ink))
                .children(cell.swatches.iter().map(|l| swatch(self.colour_of(*l))))
                .child(div().min_w_0().truncate().child(cell.text))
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
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                    this.tables_focus.focus(window, cx);
                    let modifiers = e.modifiers();
                    this.choose_table_row(
                        dock,
                        row,
                        modifiers.shift || modifiers.platform || modifiers.control,
                        cx,
                    );
                }))
                .into_any_element(),
        )
    }

    fn table_row_selected(&self, dock: TableTab, row: usize) -> bool {
        let facts = &self.design.facts;
        match (dock, &self.selection) {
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
                let on = facts
                    .copper
                    .get(self.board_shows.layer)
                    .copied()
                    .map(ecad_model::StackKind::Copper);
                at.is_some() && at == on
            }
            _ => false,
        }
    }

    fn choose_table_row(&mut self, dock: TableTab, row: usize, add: bool, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let facts = &design.facts;
        match dock {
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
                if let Some(ecad_model::StackKind::Copper(l)) = kind
                    && let Some(i) = design.copper_at(l)
                {
                    self.set_layer(i, cx);
                }
            }
            TableTab::Drc | TableTab::Erc | TableTab::Rules => {}
        }
    }
}

/// Where a list goes on this key, or `None` if the key means nothing to it.
pub fn step(at: Option<usize>, n: usize, e: &KeyDownEvent) -> Option<usize> {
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
