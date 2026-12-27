//! The rows of a table on screen, and choosing one.

use ecad_edit::Item;
use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Role,
    ScrollStrategy, Stateful, Styled, div, prelude::*, px, relative, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    checks::{Set, marks::severity_mark},
    layout::TableTab,
    panels::browse::groups::TO_ROUTE,
    panels::tables::{
        cells::Tone,
        columns::{Column, Table, Width},
        found::is_heading,
    },
    theme::Theme,
    widgets::{marked, press, ring, swatch, tip, wash},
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
        if let Some(set) = Set::of(tab).filter(|set| self.checks.of(*set).findings.is_none()) {
            return self.no_findings_yet(set, cx);
        }
        self.order_rows(tab, cx);
        self.tables.show_line(self.bom.made);
        let table = self.table(&self.design, tab);
        let narrowest = narrowest(&table);
        let n = self.tables.rows.len();
        let all = self.tables.ask(tab).is_empty();
        let to_route = self.only_in(tab).is_some_and(|only| only.key == TO_ROUTE);
        let nothing = if all && (self.tables.task.is_some() || to_route && self.connections.is_none()) {
            "Working…"
        } else if all && to_route {
            "Everything is routed."
        } else if all && Set::of(tab).is_some() {
            "Nothing was found."
        } else if all && self.assembly.is_some() {
            "Nothing to place on this side."
        } else if all {
            "Nothing to show."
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
                        .min_w(px(narrowest))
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
        match (Set::of(tab), tab == TableTab::Parts && self.tables.grouped) {
            (Some(set), _) => self.with_state(set, body, cx),
            (None, true) => self.with_note(body),
            (None, false) => body,
        }
    }

    /// The titles over the columns, which sort by them.
    fn column_titles(&self, tab: TableTab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let titles = div()
            .id("columns")
            .group("titles")
            .flex()
            .flex_none()
            .h(px(28.))
            .role(Role::Row);
        let table = self.table(&self.design, tab);
        if table.bom.is_some() {
            return titles.pl(px(table.gutter())).children(self.bom_titles(cx));
        }
        let sort = self.tables.sorted(tab);
        let columns = table.columns();
        let shown = columns.iter().enumerate().filter(|(i, _)| !table.leaves_out(*i));
        titles.children(shown.map(|(i, column)| {
            let mine = sort.filter(|s| s.0 == i).map(|s| s.1);
            let title = title_button(i, column, mine, &self.theme);
            share(column.width).child(title.on_click(cx.listener(move |this, _, _, cx| {
                let was = this.tables.sorted(tab);
                let down = was.is_some_and(|w| w.0 == i && !w.1);
                this.tables.sort.insert(tab, (i, down));
                cx.notify();
            })))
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
        let columns = table.columns();
        let gutter = table.gutter();
        let (line_box, is_done) = match table.bom.and_then(|_| self.line_box(row, cx)) {
            Some((line_box, is_done)) => (Some(line_box), is_done),
            None => (None, false),
        };
        let first = usize::from(table.leaves_out(0));
        let cells = columns.iter().enumerate().skip(first).map(|(c, column)| {
            let mut cell = table.cell(row, c);
            let note = cell.note.take();
            let ink = match cell.tone {
                Tone::Plain => None,
                Tone::Muted => Some(theme.ink3),
                Tone::Bad => Some(theme.err),
                Tone::Good => Some(theme.ok),
                Tone::Warning => Some(theme.warn),
            };
            share(column.width)
                .relative()
                .px(px(12.))
                // Under a heading, rows stand in from it.
                .when(c == first && table.is_grouped(), |s| s.pl(px(33.)))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(column.right, |s| s.justify_end())
                .when_some(ink, |s, ink| s.text_color(ink))
                .children(cell.mark.map(|severity| {
                    let mark = severity_mark(severity, theme).id(("mark", c));
                    // Figures are too narrow to stand beside a mark, so it has a place of its own.
                    let mark = mark.when(gutter > 0., |s| s.absolute().left(px(-4.)));
                    mark.when_some(note, |s, note| s.tooltip(tip(theme, note, String::new())))
                }))
                .children(cell.swatches.iter().map(|l| swatch(self.colour_of(*l))))
                .child(
                    div()
                        .min_w_0()
                        // What is said beside it gives way first.
                        .when(!cell.aside.is_empty(), |s| s.flex_none().max_w(relative(0.6)))
                        .truncate()
                        .child(marked(cell.shown().to_owned())),
                )
                .when(!cell.aside.is_empty(), |s| {
                    s.child(div().min_w_0().truncate().text_color(theme.ink3).child(cell.aside))
                })
                .children(cell.tag.map(|word| tag(word, theme)))
        });
        Some(
            div()
                .id(row)
                .role(Role::Row)
                .aria_selected(on)
                .relative()
                .w_full()
                .h(px(self.row_height()))
                .pl(px(gutter))
                .flex()
                .items_center()
                .rounded(px(8.))
                .hover(|s| s)
                .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
                .when(!on, |s| s.child(wash(theme.raised, 8.)))
                .when(!on && is_done, |s| s.text_color(theme.ink3))
                .children(line_box.map(|line_box| div().absolute().left(px(10.)).child(line_box)))
                .children(cells)
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    this.tables_focus.focus(window, cx);
                    let modifiers = e.modifiers();
                    this.choose_table_row(tab, row, modifiers.shift || modifiers.platform || modifiers.control, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        if let Some(set) = Set::of(tab) {
                            this.open_finding_menu(set, row, e.position, window, cx);
                        }
                    }),
                )
                .into_any_element(),
        )
    }

    fn table_row_selected(&self, tab: TableTab, row: usize) -> bool {
        let facts = &self.design.facts;
        match (tab, &self.selection) {
            (TableTab::Nets, _) => {
                facts.net_list.get(row).copied() == self.selected_net() && self.selected_net().is_some()
            }
            (TableTab::Parts, Selection::Parts(p)) if self.tables.grouped => {
                let line = self.bom.list.lines.get(row);
                line.is_some_and(|line| line.parts.iter().all(|x| p.contains(&(*x as usize))))
            }
            (TableTab::Parts, Selection::Parts(p)) => facts.part_list.get(row).is_some_and(|x| p.contains(x)),
            (TableTab::Tracks, Selection::Tracks(t)) => t.contains(&row),
            (TableTab::Vias, Selection::Vias(v)) => v.contains(&row),
            (TableTab::Areas, Selection::Things(items)) => items[..] == [Item::Zone(row as u32)],
            (TableTab::Holes, Selection::Nothing) => false,
            (TableTab::Holes, chosen) => {
                let holes = facts.holes.get(row);
                holes.is_some_and(|holes| *chosen == Selection::of(holes.items.iter().copied()))
            }
            (TableTab::TestPoints, Selection::Parts(p)) => facts.test_points.get(row).is_some_and(|t| p == &[t.0]),
            (TableTab::Changes, _) => self.compare.comparing.as_ref().and_then(|c| c.chosen) == Some(row),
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
                self.list_parts();
                if let Some(line) = self.bom.list.lines.get(row) {
                    let parts = line.parts.iter().map(|part| *part as usize).collect();
                    self.select(Selection::Parts(parts), false, cx);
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
            TableTab::Areas => self.select(Selection::Things(vec![Item::Zone(row as u32)]), false, cx),
            TableTab::Holes => {
                if let Some(holes) = facts.holes.get(row) {
                    self.select(Selection::of(holes.items.iter().copied()), false, cx);
                }
            }
            TableTab::TestPoints => {
                if let Some(&(part, _)) = facts.test_points.get(row) {
                    self.select(Selection::Parts(vec![part]), false, cx);
                }
            }
            TableTab::Changes => self.choose_difference(row, cx),
            TableTab::Drc => self.choose_finding(Set::Board, row, cx),
            TableTab::Erc => self.choose_finding(Set::Schematic, row, cx),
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

/// The room of a column, in the titles and in every row.
pub(crate) fn share(width: Width) -> Div {
    match width {
        Width::Share(w) => div().flex_none().min_w_0().w(relative(w / 100.)),
        Width::Rest => div().flex_1().min_w_0(),
        Width::Pixels(w) => div().flex_none().w(px(w)),
        Width::RestFrom(w) => div().flex_1().min_w(px(w)),
    }
}

/// How narrow a table can get before it scrolls to the side.
pub(super) fn narrowest(table: &Table) -> f32 {
    let columns = table.columns();
    let pixels = |column: &Column| match column.width {
        Width::Pixels(w) | Width::RestFrom(w) => w,
        Width::Share(_) | Width::Rest => 0.,
    };
    let set: f32 = columns.iter().map(pixels).sum();
    match set {
        // The margins at both sides come on top.
        1.0.. => set + 12. + table.gutter(),
        _ => match table.tab {
            TableTab::Nets => 800.,
            TableTab::Drc | TableTab::Changes => 620.,
            TableTab::Tracks | TableTab::Areas => 560.,
            _ if columns.len() > 7 => 620.,
            _ => 480.,
        },
    }
}

/// The title over a column, with an arrow when the table is sorted by it.
pub(crate) fn title_button(at: usize, column: &Column, sort: Option<bool>, theme: &Theme) -> Stateful<Div> {
    let arrow = sort.map_or("", |down| if down { " ↓" } else { " ↑" });
    let over = theme.ink;
    press(("column", at), format!("Sort by {}", column.title), theme)
        .role(Role::ColumnHeader)
        .w_full()
        .h(px(28.))
        .px(px(12.))
        .when(column.right, |s| s.justify_end())
        .rounded(px(6.))
        .text_color(if sort.is_some() { theme.ink } else { theme.ink3 })
        .hover(move |s| s.text_color(over))
        .child(div().min_w_0().truncate().child(format!("{}{arrow}", column.title)))
}

/// A word that stands apart from the text before it.
fn tag(word: &'static str, theme: &Theme) -> Div {
    div()
        .flex_none()
        .px(px(6.))
        .rounded(px(5.))
        .bg(theme.field)
        .text_size(px(11.5))
        .text_color(theme.ink2)
        .child(word)
}
