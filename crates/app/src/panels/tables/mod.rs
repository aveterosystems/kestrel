//! The tables panel: nets, parts, tracks, vias, the layer stack, checks and rules.
//!
//! - `columns` and `cells`: what each table holds; `order`: filtering and sorting it; `csv`: saving it
//! - `view`: the rows on screen; `head`: the tabs and the filter over them
//! - `rules`: the page of design rules

pub(super) mod cells;
mod columns;
mod csv;
mod head;
mod order;
mod rules;
#[cfg(test)]
mod tests;
pub(super) mod view;

use std::{collections::BTreeMap, sync::Arc};

use gpui::{AppContext, Context, ScrollStrategy, Task, UniformListScrollHandle, Window};

use crate::{
    design::Design,
    layout::{Panel, TableTab},
    panels::tables::{columns::Table, view::LONG},
    settings::Unit,
    workspace::Workspace,
};

type Stamp = (TableTab, bool, Option<(usize, bool)>, String, Unit, u32);

#[derive(Default)]
pub struct TablesPanel {
    pub grouped: bool,
    /// The column each table is sorted by, and whether it runs downwards.
    sort: BTreeMap<TableTab, (usize, bool)>,
    asks: BTreeMap<TableTab, String>,
    pub rows: Arc<Vec<u32>>,
    stamp: Option<Stamp>,
    task: Option<Task<()>>,
    scroll: UniformListScrollHandle,
}

impl TablesPanel {
    pub fn ask(&self, dock: TableTab) -> String {
        self.asks.get(&dock).cloned().unwrap_or_default()
    }

    pub fn scroll_to(&self, at: gpui::Point<gpui::Pixels>) {
        self.scroll.0.borrow().base_handle.set_offset(at);
    }

    fn sorted(&self, dock: TableTab) -> Option<(usize, bool)> {
        let first = matches!(dock, TableTab::Nets) || (dock == TableTab::Parts && !self.grouped);
        self.sort.get(&dock).copied().or(first.then_some((0, false)))
    }
}

impl Workspace {
    fn table<'a>(&self, design: &'a Design, dock: TableTab) -> Table<'a> {
        Table {
            design,
            dock,
            grouped: self.tables.grouped,
            unit: self.unit(),
        }
    }

    pub fn filter_table(&mut self, ask: String) {
        if let Some(d) = self.settings.layout.dock {
            self.tables.asks.insert(d, ask);
        }
    }

    pub fn table_file_name(&self) -> &'static str {
        match self.settings.layout.dock {
            Some(TableTab::Nets) => "nets",
            Some(TableTab::Tracks) => "tracks",
            Some(TableTab::Stack) => "layer-stack",
            Some(TableTab::Vias) => "vias",
            _ => "parts",
        }
    }

    /// Puts the rows in order again when anything they depend on has changed.
    fn order_rows(&mut self, dock: TableTab, cx: &mut Context<Self>) {
        let (sort, ask) = (self.tables.sorted(dock), self.tables.ask(dock));
        let stamp = (dock, self.tables.grouped, sort, ask.clone(), self.unit(), self.edition);
        if self.tables.stamp.as_ref() == Some(&stamp) {
            return;
        }
        let same = self
            .tables
            .stamp
            .as_ref()
            .is_some_and(|s| (s.0, s.1, s.5) == (stamp.0, stamp.1, stamp.5));
        self.tables.stamp = Some(stamp);
        if !same {
            self.tables.rows = Arc::default();
            self.tables.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        let (grouped, unit) = (self.tables.grouped, self.unit());
        if self.table(&self.design, dock).len() <= LONG {
            self.tables.task = None;
            self.tables.rows = Arc::new(self.table(&self.design, dock).order(sort, &ask));
            return;
        }
        let design = self.design.clone();
        let work = cx.background_spawn(async move {
            let table = Table {
                design: &design,
                dock,
                grouped,
                unit,
            };
            table.order(sort, &ask)
        });
        self.tables.task = Some(cx.spawn(async move |this, cx| {
            let rows = work.await;
            let _ = this.update(cx, |this, cx| {
                this.tables.rows = Arc::new(rows);
                cx.notify();
            });
        }));
    }

    pub fn show_table(&mut self, dock: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.settings.layout.is_seen(Panel::Tables);
        let asked = self.tables.ask(dock);
        self.inputs.tables.update(cx, |i, cx| i.set_value(asked, window, cx));
        if was {
            self.settings.layout.dock = Some(dock);
            self.save_settings_soon(cx);
        } else {
            self.change_layout(cx, |l| {
                l.dock = Some(dock);
                l.show(Panel::Tables, true);
            });
        }
        cx.notify();
    }
}
