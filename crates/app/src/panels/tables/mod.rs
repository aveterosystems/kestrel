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

type Stamp = (TableTab, bool, Option<(usize, bool)>, String, Unit, u32);

/// The state of the tables panel.
#[derive(Default)]
pub(crate) struct TablesPanel {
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
    fn table<'a>(&self, design: &'a Design, tab: TableTab) -> Table<'a> {
        Table {
            design,
            tab,
            grouped: self.tables.grouped,
            unit: self.unit(),
        }
    }

    pub(crate) fn filter_table(&mut self, ask: String) {
        if let Some(d) = self.settings.layout.dock {
            self.tables.asks.insert(d, ask);
        }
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

    /// Puts the rows in order again when anything they depend on has changed.
    fn order_rows(&mut self, tab: TableTab, cx: &mut Context<Self>) {
        let (sort, ask) = (self.tables.sorted(tab), self.tables.ask(tab));
        let stamp = (tab, self.tables.grouped, sort, ask.clone(), self.unit(), self.edition);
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
        if self.table(&self.design, tab).len() <= LONG {
            self.tables.task = None;
            self.tables.rows = Arc::new(self.table(&self.design, tab).order(sort, &ask));
            return;
        }
        let design = self.design.clone();
        let work = cx.background_spawn(async move {
            let table = Table {
                design: &design,
                tab,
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
