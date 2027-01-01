//! Choosing a row of a table: what is in it is selected, and shown on the drawings.

use ecad_edit::Item;
use gpui::Context;

use crate::{
    checks::Set,
    layout::TableTab,
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn table_row_selected(&self, tab: TableTab, row: usize) -> bool {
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
            (TableTab::Needs, _) => self.is_chosen_need(row),
            (TableTab::Finish, Selection::Parts(p)) => {
                let one = self.layout_needs.unfinished.as_ref().and_then(|list| list.get(row));
                one.is_some_and(|one| one.parts() == &p[..])
            }
            (TableTab::Drc | TableTab::Erc, _) => {
                let chosen = self.chosen_finding().map(|(chosen, _)| (chosen.set.tab(), chosen.at));
                chosen == Some((tab, row))
            }
            _ => false,
        }
    }

    pub(super) fn choose_table_row(&mut self, tab: TableTab, row: usize, add: bool, cx: &mut Context<Self>) {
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
            TableTab::Needs => self.choose_need(row, cx),
            TableTab::Finish => self.choose_unfinished(row, cx),
            TableTab::Drc => self.choose_finding(Set::Board, row, cx),
            TableTab::Erc => self.choose_finding(Set::Schematic, row, cx),
        }
    }
}
