//! The tables panel: what the checks found, and all nets, parts, tracks and vias.
//!
//! - `columns` and `cells`: what each table holds; `found`: those of what the checks found; `changes`: those of what
//!   differs from an earlier version; `needs`: those of what the layout needs; `finish`: those of what looks unfinished; `areas` and `holes`: those of copper areas and of holes; `order`: filtering and
//!   sorting it; `only`: showing one group of nets; `csv`: saving it
//! - `view`: the rows on screen; `choosing`: choosing one; `head`: the tabs and the filter over them

mod areas;
pub(crate) mod cells;
mod changes;
mod choosing;
pub(crate) mod columns;
mod csv;
mod finish;
pub(crate) mod found;
mod head;
mod holes;
mod needs;
mod only;
mod order;
#[cfg(test)]
mod tests;
pub(crate) mod view;

pub(crate) use columns::{TABS, tab_of};
pub(crate) use only::Only;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use ecad_model::{NetId, Point};
use gpui::{AppContext, Context, ScrollStrategy, Task, UniformListScrollHandle, Window};

use crate::{
    bom::BomRows,
    checks::{Set, finding::Findings},
    design::Design,
    layout::{Panel, TableTab},
    panels::tables::{
        columns::Table,
        found::{Folding, Found, Show},
        view::LONG,
    },
    settings::Unit,
    workspace::Workspace,
};

/// What the rows on show depend on.
#[derive(Clone, PartialEq)]
struct Stamp {
    list: List,
    only: Option<Arc<Vec<NetId>>>,
    sort: Option<(usize, bool)>,
    ask: String,
    unit: Unit,
    from: Point,
    /// Whether it is known yet what is joined.
    connected: bool,
    show: Show,
    by_kind: bool,
    /// Which state of the board they are of, and of what is worked out from it.
    board: [u64; 3],
    /// Which list of parts by kind they are of.
    bom: u32,
    /// Which list of layout needs they are of.
    needs: u32,
}

/// Which rows there are to choose from.
#[derive(Clone, PartialEq)]
struct List {
    tab: TableTab,
    grouped: bool,
    only_doubts: bool,
    /// The lines without a datasheet, if only those are listed.
    undocumented: Option<Arc<BTreeSet<usize>>>,
    /// The group of nets it is limited to.
    only: Option<String>,
    edition: u32,
    /// Which run of the checks it is about.
    run: u32,
    /// Which comparison with an earlier version it is about.
    compared: u32,
}

/// The state of the tables panel.
pub(crate) struct TablesPanel {
    pub grouped: bool,
    /// The nets the table of nets is limited to.
    pub only: Option<Only>,
    /// The column each table is sorted by, and whether it runs downwards.
    sort: BTreeMap<TableTab, (usize, bool)>,
    asks: BTreeMap<TableTab, String>,
    /// Which findings each table of the checks lists.
    pub show: [Show; 2],
    /// Those of one kind under a heading of their own.
    pub by_kind: bool,
    pub folding: Folding,
    /// The rows on show.
    pub rows: Arc<Vec<u32>>,
    /// The same with those under folded headings.
    pub all_rows: Arc<Vec<u32>>,
    stamp: Option<Stamp>,
    task: Option<Task<()>>,
    scroll: UniformListScrollHandle,
    /// A line of the bill of materials to bring into view once the rows on show have it.
    pub line_to_show: Option<usize>,
    /// What the list held last, to go back to from another tab.
    pub listed: TableTab,
}

impl Default for TablesPanel {
    fn default() -> Self {
        Self {
            grouped: false,
            only: None,
            sort: BTreeMap::new(),
            asks: BTreeMap::new(),
            show: [Show::All; 2],
            by_kind: true,
            folding: Folding::default(),
            rows: Arc::default(),
            all_rows: Arc::default(),
            stamp: None,
            task: None,
            scroll: UniformListScrollHandle::new(),
            line_to_show: None,
            listed: TableTab::Nets,
        }
    }
}

impl TablesPanel {
    pub(crate) fn ask(&self, tab: TableTab) -> String {
        self.asks.get(&tab).cloned().unwrap_or_default()
    }

    pub(crate) fn scroll_to(&self, at: gpui::Point<gpui::Pixels>) {
        self.scroll.0.borrow().base_handle.set_offset(at);
    }

    /// Whether the rows are those of this table, as they now stand in it.
    pub(crate) fn lists(&self, tab: TableTab) -> bool {
        self.stamp.as_ref().is_some_and(|stamp| stamp.list.tab == tab) && self.task.is_none()
    }

    /// The rows on show, if they are lines of this list of parts.
    pub(crate) fn lines_of(&self, made: u32) -> Option<&[u32]> {
        let is_current = |stamp: &Stamp| stamp.list.grouped && stamp.bom == made;
        let is_shown = self.task.is_none() && self.stamp.as_ref().is_some_and(is_current);
        is_shown.then(|| &self.rows[..])
    }

    /// Brings the line that was asked for into view, as the rows have it by now.
    fn show_line(&mut self, made: u32) {
        let rows = self.line_to_show.and_then(|line| Some((line, self.lines_of(made)?)));
        let Some((line, rows)) = rows else { return };
        if let Some(row) = rows.iter().position(|row| *row as usize == line) {
            self.reveal(row);
        }
        self.line_to_show = None;
    }

    pub(crate) fn reveal(&self, row: usize) {
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    fn sorted(&self, tab: TableTab) -> Option<(usize, bool)> {
        let first = matches!(tab, TableTab::Nets) || (tab == TableTab::Parts && !self.grouped);
        self.sort.get(&tab).copied().or(first.then_some((0, false)))
    }
}

impl Workspace {
    pub(crate) fn table<'a>(&'a self, design: &'a Design, tab: TableTab) -> Table<'a> {
        Table {
            design,
            connections: self.connections.as_deref(),
            tab,
            bom: (self.tables.grouped && tab == TableTab::Parts).then(|| BomRows {
                only: self.datasheets.missing.only().map(|lines| &**lines),
                ..self.bom.rows(&self.settings.bom.now)
            }),
            only: self.only_in(tab).map(|only| &only.nets[..]),
            found: self.findings_behind(tab).map(|findings| Found {
                findings,
                show: self.show_in(tab),
                by_kind: self.tables.by_kind,
            }),
            unit: self.unit(),
            from: self.measured_from(),
            changes: self.compare.comparing.as_ref().map(|c| &c.differences[..]),
            needs: self.layout_needs.list.as_ref().map(|list| &list[..]),
            unfinished: self.layout_needs.unfinished.as_ref().map(|list| &list[..]),
        }
    }

    /// The findings a table tells of. The table of nets counts those on the board.
    fn findings_behind(&self, tab: TableTab) -> Option<&Arc<Findings>> {
        self.checks.of(Set::of(tab).unwrap_or(Set::Board)).findings.as_ref()
    }

    fn show_in(&self, tab: TableTab) -> Show {
        Set::of(tab).map_or(Show::All, |set| self.tables.show[set as usize])
    }

    pub(crate) fn filter_table(&mut self, ask: String) {
        if let Some(d) = self.settings.layout.dock {
            self.tables.asks.insert(d, ask);
        }
    }

    pub(crate) fn filter_findings(&mut self, set: Set, ask: String) {
        self.tables.asks.insert(set.tab(), ask);
    }

    fn table_file_name(&self) -> &'static str {
        match self.settings.layout.dock {
            Some(TableTab::Nets) => "nets",
            Some(TableTab::Tracks) => "tracks",
            Some(TableTab::Vias) => "vias",
            Some(TableTab::Areas) => "copper-areas",
            Some(TableTab::Holes) => "holes",
            Some(TableTab::TestPoints) => "test-points",
            Some(TableTab::Changes) => "changes",
            Some(TableTab::Needs) => "layout-needs",
            Some(TableTab::Finish) => "unfinished",
            Some(TableTab::Drc) => "board-checks",
            Some(TableTab::Erc) => "schematic-checks",
            _ => "parts",
        }
    }

    /// What the rows of a table depend on now.
    fn stamp(&self, tab: TableTab) -> Stamp {
        let grouped = self.tables.grouped && tab == TableTab::Parts;
        let list = List {
            tab,
            grouped,
            only_doubts: grouped && self.bom.rows(&self.settings.bom.now).only_doubts,
            undocumented: self.datasheets.missing.only().filter(|_| grouped).cloned(),
            only: self.only_in(tab).map(|only| only.key.clone()),
            edition: self.edition,
            run: self.checks.of(Set::of(tab).unwrap_or(Set::Board)).run,
            compared: self.compare.made,
        };
        Stamp {
            // The bill of materials comes sorted.
            sort: self.tables.sorted(tab).filter(|_| !list.grouped),
            list,
            only: self.only_in(tab).map(|only| only.nets.clone()),
            ask: self.tables.ask(tab),
            unit: self.unit(),
            from: self.measured_from(),
            connected: self.connections.is_some(),
            show: self.show_in(tab),
            by_kind: self.tables.by_kind,
            board: [self.editing.revision, self.editing.caught_up, self.connected],
            bom: self.bom.made,
            needs: self.layout_needs.made,
        }
    }

    /// Puts the rows in order again when anything they depend on has changed.
    fn order_rows(&mut self, tab: TableTab, cx: &mut Context<Self>) {
        if self.tables.grouped && tab == TableTab::Parts {
            self.list_parts();
            self.find_missing_datasheets();
        }
        let stamp = self.stamp(tab);
        if self.tables.stamp.as_ref() == Some(&stamp) {
            return;
        }
        if self.tables.stamp.as_ref().is_none_or(|s| s.list != stamp.list) {
            (self.tables.rows, self.tables.all_rows) = Default::default();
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
            let rows = table.order(stamp.sort, &stamp.ask);
            self.take_rows(tab, rows);
            return;
        }
        let (design, connections) = (self.design.clone(), self.connections.clone());
        let findings = self.findings_behind(tab).cloned();
        let changes = self.compare.comparing.as_ref().map(|c| c.differences.clone());
        let needs = self.layout_needs.list.clone();
        let unfinished = self.layout_needs.unfinished.clone();
        let bom = stamp.list.grouped.then(|| {
            (
                self.bom.list.clone(),
                self.bom.review.clone(),
                self.settings.bom.now.clone(),
            )
        });
        let work = cx.background_spawn(async move {
            let table = Table {
                design: &design,
                connections: connections.as_deref(),
                tab,
                bom: bom.as_ref().map(|(list, review, set)| BomRows {
                    list,
                    review,
                    set,
                    only_doubts: stamp.list.only_doubts,
                    only: stamp.list.undocumented.as_deref(),
                    has_boxes: false,
                }),
                only: stamp.only.as_ref().map(|nets| &nets[..]),
                found: findings.as_deref().map(|findings| Found {
                    findings,
                    show: stamp.show,
                    by_kind: stamp.by_kind,
                }),
                unit: stamp.unit,
                from: stamp.from,
                changes: changes.as_ref().map(|all| &all[..]),
                needs: needs.as_ref().map(|list| &list[..]),
                unfinished: unfinished.as_ref().map(|list| &list[..]),
            };
            table.order(stamp.sort, &stamp.ask)
        });
        self.tables.task = Some(cx.spawn(async move |this, cx| {
            let rows = work.await;
            let _ = this.update(cx, |this, cx| {
                this.take_rows(tab, rows);
                this.tables.task = None;
                cx.notify();
            });
        }));
    }

    /// Shows rows that have been put in order.
    fn take_rows(&mut self, tab: TableTab, rows: Vec<u32>) {
        self.tables.all_rows = Arc::new(rows);
        self.fold_rows(tab);
    }

    /// Leaves out the rows under headings that are folded.
    pub(crate) fn fold_rows(&mut self, tab: TableTab) {
        let is_filtered = !self.tables.ask(tab).is_empty();
        let findings = Set::of(tab).and_then(|_| self.findings_behind(tab).cloned());
        let tables = &mut self.tables;
        tables.rows = match findings {
            Some(findings) => Arc::new(tables.folding.seen(&tables.all_rows, &findings, is_filtered)),
            None => tables.all_rows.clone(),
        };
    }

    pub(crate) fn show_table(&mut self, tab: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.settings.layout.is_seen(Panel::Tables);
        let asked = self.tables.ask(tab);
        if columns::tab_of(tab) == TableTab::Nets {
            self.tables.listed = tab;
        }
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

    /// The checks of the drawing that is worked on.
    pub(crate) fn checks_tab(&self) -> TableTab {
        match self.sheet_active() {
            true => TableTab::Erc,
            false => TableTab::Drc,
        }
    }

    /// Brings the tables back as they were left, or with the checks.
    pub(crate) fn open_tables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.settings.layout.dock.unwrap_or(self.checks_tab());
        self.show_table(tab, window, cx);
    }
}
