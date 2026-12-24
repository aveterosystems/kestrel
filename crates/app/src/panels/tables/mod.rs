//! The tables panel: nets, parts, tracks, vias, the layer stack, checks and rules.
//!
//! - `columns` and `cells`: what each table holds; `order`: filtering and sorting it; `csv`: saving it
//! - `view`: the rows on screen; `head`: the tabs and the filter over them
//! - `rules`: the page of design rules

pub(crate) mod cells;
mod columns;
mod csv;
mod head;
mod order;
mod rules;
#[cfg(test)]
mod tests;
pub(crate) mod view;

use std::{collections::BTreeMap, sync::Arc};

use gpui::{AppContext, Context, ScrollStrategy, Task, UniformListScrollHandle, Window};

use crate::{
    design::Design,
    layout::{Panel, TableTab},
    panels::tables::{columns::Table, view::LONG},
    settings::Unit,
    workspace::Workspace,
};

/// What the rows on show depend on.
#[derive(Clone, PartialEq)]
struct Stamp {
    list: List,
    sort: Option<(usize, bool)>,
    ask: String,
    unit: Unit,
    /// Whether it is known yet what is joined.
    connected: bool,
    /// Which state of the board they are of, and of what is worked out from it.
    board: [u64; 3],
}

/// Which rows there are to choose from.
#[derive(Clone, PartialEq)]
struct List {
    tab: TableTab,
    grouped: bool,
    to_route: bool,
    edition: u32,
}

/// The state of the tables panel.
#[derive(Default)]
pub(crate) struct TablesPanel {
    pub grouped: bool,
    /// Only the nets that have connections left to route.
    pub to_route: bool,
    /// The column each table is sorted by, and whether it runs downwards.
    sort: BTreeMap<TableTab, (usize, bool)>,
    asks: BTreeMap<TableTab, String>,
    pub rows: Arc<Vec<u32>>,
    stamp: Option<Stamp>,
    task: Option<Task<()>>,
    scroll: UniformListScrollHandle,
}

impl TablesPanel {
    pub(crate) fn ask(&self, tab: TableTab) -> String {
        self.asks.get(&tab).cloned().unwrap_or_default()
    }

    pub(crate) fn scroll_to(&self, at: gpui::Point<gpui::Pixels>) {
        self.scroll.0.borrow().base_handle.set_offset(at);
    }

    fn sorted(&self, tab: TableTab) -> Option<(usize, bool)> {
        let first = matches!(tab, TableTab::Nets) || (tab == TableTab::Parts && !self.grouped);
        self.sort.get(&tab).copied().or(first.then_some((0, false)))
    }
}

impl Workspace {
    fn table<'a>(&'a self, design: &'a Design, tab: TableTab) -> Table<'a> {
        Table {
            design,
            connections: self.connections.as_deref(),
            tab,
            grouped: self.tables.grouped,
            to_route: self.tables.to_route && tab == TableTab::Nets,
            unit: self.unit(),
        }
    }

    pub(crate) fn filter_table(&mut self, ask: String) {
        if let Some(d) = self.settings.layout.dock {
            self.tables.asks.insert(d, ask);
        }
    }

    /// Lists the nets that still have something to route.
    pub(crate) fn show_to_route(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tables.to_route = true;
        self.tables.asks.remove(&TableTab::Nets);
        self.show_table(TableTab::Nets, window, cx);
    }

    fn table_file_name(&self) -> &'static str {
        match self.settings.layout.dock {
            Some(TableTab::Nets) => "nets",
            Some(TableTab::Tracks) => "tracks",
            Some(TableTab::Stack) => "layer-stack",
            Some(TableTab::Vias) => "vias",
            _ => "parts",
        }
    }

    /// What the rows of a table depend on now.
    fn stamp(&self, tab: TableTab) -> Stamp {
        let list = List {
            tab,
            grouped: self.tables.grouped,
            to_route: self.table(&self.design, tab).to_route,
            edition: self.edition,
        };
        Stamp {
            list,
            sort: self.tables.sorted(tab),
            ask: self.tables.ask(tab),
            unit: self.unit(),
            connected: self.connections.is_some(),
            board: [self.editing.revision, self.editing.caught_up, self.connected],
        }
    }

    /// Puts the rows in order again when anything they depend on has changed.
    fn order_rows(&mut self, tab: TableTab, cx: &mut Context<Self>) {
        let stamp = self.stamp(tab);
        if self.tables.stamp.as_ref() == Some(&stamp) {
            return;
        }
        if self.tables.stamp.as_ref().is_none_or(|s| s.list != stamp.list) {
            self.tables.rows = Arc::default();
            self.tables.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.tables.stamp = Some(stamp.clone());
        self.tables.task = None;
        let table = self.table(&self.design, tab);
        // What was deleted cannot be shown while the rows are put in order again.
        let count = table.len();
        if self.tables.rows.iter().any(|&row| row as usize >= count) {
            let left = self.tables.rows.iter().copied().filter(|&row| (row as usize) < count);
            self.tables.rows = Arc::new(left.collect());
        }
        let table = self.table(&self.design, tab);
        if table.len() <= LONG {
            self.tables.rows = Arc::new(table.order(stamp.sort, &stamp.ask));
            return;
        }
        let (design, connections) = (self.design.clone(), self.connections.clone());
        let work = cx.background_spawn(async move {
            let table = Table {
                design: &design,
                connections: connections.as_deref(),
                tab,
                grouped: stamp.list.grouped,
                to_route: stamp.list.to_route,
                unit: stamp.unit,
            };
            table.order(stamp.sort, &stamp.ask)
        });
        self.tables.task = Some(cx.spawn(async move |this, cx| {
            let rows = work.await;
            let _ = this.update(cx, |this, cx| {
                this.tables.rows = Arc::new(rows);
                this.tables.task = None;
                cx.notify();
            });
        }));
    }

    pub(crate) fn show_table(&mut self, tab: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.settings.layout.is_seen(Panel::Tables);
        let asked = self.tables.ask(tab);
        self.inputs.tables.update(cx, |i, cx| i.set_value(asked, window, cx));
        if was {
            self.settings.layout.dock = Some(tab);
            self.save_settings_soon(cx);
        } else {
            self.change_layout(cx, |l| {
                l.dock = Some(tab);
                l.show(Panel::Tables, true);
            });
        }
        cx.notify();
    }
}
