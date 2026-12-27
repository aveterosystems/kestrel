//! Filtering and sorting a table.

use crate::{
    design::names::{by_name, is_found},
    layout::TableTab,
    panels::tables::{areas, cells::Cell, columns::Table},
};

impl Table<'_> {
    /// The rows to show, in order: those asked for, with the asked-for text in any column, sorted.
    pub(crate) fn order(&self, sort: Option<(usize, bool)>, ask: &str) -> Vec<u32> {
        let ask = ask.trim().to_lowercase();
        let columns = self.columns().len();
        let is_of_checks = matches!(self.tab, TableTab::Drc | TableTab::Erc);
        let has = |row: &u32| {
            ask.is_empty()
                || (0..columns).any(|c| is_found(self.cell(*row as usize, c).shown(), &ask))
                || is_of_checks && self.kind_title(*row).to_lowercase().contains(&ask)
        };
        let is_wanted = |row: &u32| match (self.tab, self.only) {
            (TableTab::Nets, Some(only)) => {
                let net = self.design.facts.net_list.get(*row as usize);
                net.is_some_and(|net| only.binary_search(net).is_ok())
            }
            (TableTab::Areas, _) => self
                .design
                .board
                .zones
                .get(*row as usize)
                .is_some_and(|zone| areas::is_listed(zone)),
            _ => true,
        };
        let only_doubts = self.bom.filter(|bom| bom.only_doubts);
        let shown = |row: &u32| match only_doubts {
            Some(bom) => bom.review.doubts.contains_key(&(*row as usize)),
            None => !is_of_checks || self.lets_through(*row),
        };
        let only = self.bom.and_then(|bom| bom.only);
        let rows: Vec<u32> = (0..self.len() as u32)
            .filter(|row| only.is_none_or(|only| only.contains(&(*row as usize))))
            .filter(is_wanted)
            .filter(shown)
            .filter(has)
            .collect();
        let rows = self.sorted(rows, sort);
        if is_of_checks { self.with_headings(rows) } else { rows }
    }

    fn sorted(&self, rows: Vec<u32>, sort: Option<(usize, bool)>) -> Vec<u32> {
        let Some((column, down)) = sort else { return rows };
        let mut keyed: Vec<(Cell, u32)> = rows.into_iter().map(|r| (self.cell(r as usize, column), r)).collect();
        keyed.sort_by(|(a, i), (b, j)| {
            let order = match (a.number, b.number) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                _ => by_name(&a.text, &b.text),
            };
            // Equal rows keep their own order either way up.
            (if down { order.reverse() } else { order }).then(i.cmp(j))
        });
        keyed.into_iter().map(|(_, r)| r).collect()
    }
}
