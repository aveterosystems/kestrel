//! The rows of the kind chosen that match what was typed, and the holes of the board grouped by size.

use std::collections::BTreeMap;

use ecad_edit::Item;
use ecad_model::{Board, NetId, Nm};
use ecad_rules::Pair;
use gpui::Context;

use crate::{
    design::names::{by_name, is_found, net_short},
    panels::browse::{BrowseKind, BrowseList, Hole},
    workspace::Workspace,
};

impl Workspace {
    /// Works out which rows the browser lists.
    pub(crate) fn fill_browser(&mut self, cx: &mut Context<Self>) {
        let ask = self.inputs.browse.read(cx).value().trim().to_lowercase();
        let kind = self.browser.kind;
        self.browser.holes = holes_by_size(&self.design.board);
        self.browser.pairs = ecad_rules::pairs(&self.design.board);
        self.browser.signals = self.find_signals();
        self.browser.rules = self.every_rule();
        let candidates = self.browse_candidates(kind);
        self.browser.rows = if self.browser.list == BrowseList::Sheets {
            vec![]
        } else {
            candidates
                .into_iter()
                .filter(|&i| ask.is_empty() || self.row_matches(kind, i, &ask))
                .collect()
        };
        cx.notify();
    }

    /// Every row of a kind, before filtering.
    fn browse_candidates(&self, kind: BrowseKind) -> Vec<u32> {
        let board = &self.design.board;
        let count = |n: usize| (0..n as u32).collect();
        match kind {
            BrowseKind::Parts => count(self.design.facts.part_list.len()),
            BrowseKind::Classes => count(board.classes.len()),
            BrowseKind::Pairs => positive_halves(board, &self.browser.pairs)
                .into_iter()
                .map(|n| n.0)
                .collect(),
            BrowseKind::Areas => (0..board.zones.len() as u32)
                .filter(|z| board.zones[*z as usize].keepout.is_none())
                .collect(),
            BrowseKind::Signals => count(self.browser.signals.len()),
            BrowseKind::Holes => count(self.browser.holes.len()),
            BrowseKind::Rules => count(self.browser.rules.len()),
            BrowseKind::Footprint | BrowseKind::Symbol => count(self.library_row_count()),
        }
    }

    /// Whether a row has what was typed in its name, or in its second column where that is a name too.
    fn row_matches(&self, kind: BrowseKind, i: u32, ask: &str) -> bool {
        let Some((name, small)) = self.browse_row_text(kind, i) else {
            return false;
        };
        let small_is_a_name = matches!(
            kind,
            BrowseKind::Parts | BrowseKind::Areas | BrowseKind::Footprint | BrowseKind::Symbol
        );
        is_found(&name, ask) || small_is_a_name && is_found(&small, ask)
    }
}

/// The positive half of each differential pair the names of the nets make, in name order.
pub(super) fn positive_halves(board: &Board, pairs: &[Option<Pair>]) -> Vec<NetId> {
    let mut halves: Vec<NetId> = pairs
        .iter()
        .enumerate()
        .filter(|(_, pair)| pair.as_ref().is_some_and(|p| p.is_positive))
        .map(|(n, _)| NetId(n as u32))
        .collect();
    let name = |n: &NetId| net_short(&board.nets[n.0 as usize].name);
    halves.sort_by(|a, b| by_name(&name(a), &name(b)));
    halves
}

/// Every hole in a pad or via, grouped by size, smallest first.
pub(super) fn holes_by_size(board: &Board) -> Vec<Hole> {
    let mut sizes: BTreeMap<(Nm, Nm), Hole> = BTreeMap::new();
    let mut add = |size: (Nm, Nm), item: Item| {
        let hole = sizes.entry(size).or_insert(Hole {
            size,
            count: 0,
            items: vec![],
        });
        hole.count += 1;
        // A part is selected once, however many holes of the size it has.
        if hole.items.last() != Some(&item) {
            hole.items.push(item);
        }
    };
    for (f, footprint) in board.footprints.iter().enumerate() {
        for size in footprint.pads.iter().filter_map(|pad| pad.drill) {
            add(size, Item::Footprint(f as u32));
        }
    }
    for (v, via) in board.vias.iter().enumerate() {
        add((via.drill, via.drill), Item::Via(v as u32));
    }
    sizes.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn every_hole_is_in_one_group_and_the_groups_go_from_small_to_large() {
        let board = &example::design().board;
        let holes = holes_by_size(board);
        let pads = board
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .filter(|p| p.drill.is_some())
            .count();
        let listed: usize = holes.iter().map(|h| h.count).sum();
        assert_eq!(listed, pads + board.vias.len());
        // Each part is chosen once for a size, however many holes of it it has.
        assert!(holes.iter().all(|h| h.items.len() <= h.count));
        assert!(holes.windows(2).all(|w| w[0].size < w[1].size));
        assert!(!holes.is_empty());
    }

    #[test]
    fn a_pair_is_listed_once_by_its_positive_half() {
        let mut board = Board::default();
        let net = |name: &str| ecad_model::Net {
            name: name.into(),
            class: 0,
        };
        board.nets = vec![
            net(""),
            net("USB_N"),
            net("USB_P"),
            net("CLK+"),
            net("GND"),
            net("CLK-"),
        ]
        .into();
        assert_eq!(
            positive_halves(&board, &ecad_rules::pairs(&board)),
            [NetId(3), NetId(2)]
        );
    }
}
