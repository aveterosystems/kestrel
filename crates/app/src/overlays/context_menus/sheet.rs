//! What a right click offers on a sheet.

use gpui::App;

use super::{Lines, leading, sections};
use crate::{
    commands::groups::{ARRANGE, ASSEMBLY, LABEL, MOVE, PLACE_ON_SHEET, SELECT, VIEW_OF_SHEET, WIRE},
    overlays::MenuLine,
    workspace::Workspace,
};

impl Workspace {
    /// With nothing selected, or only a net.
    pub(super) fn sheet_menu(&self) -> Lines {
        let net = self.selected_net();
        sections([
            only([
                self.leading_to("Wire", WIRE),
                self.leading_to("Label", LABEL),
                self.leading_to("Place", PLACE_ON_SHEET),
                self.leading_to("Select", SELECT),
                self.leading_to("View", VIEW_OF_SHEET),
            ]),
            only([net.and_then(|net| leading(self.net_title(net), self.lines_of_net(net)))]),
            self.lines(&["paste"]),
            self.lines(&["arrange", "annotate"]),
            self.lines(&["titleblock"]),
        ])
    }

    /// What can be done with things on the sheet.
    pub(super) fn drawn_menu(&self, cx: &App) -> Lines {
        let at = self.pointer_on_sheet();
        let [cells, insert, remove] = self.table_lines(at);
        if self.has_only_cells() {
            let clear = self.command_item("delete").map(|line| line.named("Clear text"));
            return sections([cells, insert, remove, only([clear]), self.last_lines()]);
        }
        let corner = at.and_then(|at| self.sheet_corner_line(at, cx)).map(Some);
        let mut first = self.usable_lines(MOVE);
        let net = self.selected_net();
        if self.selected_wire().is_some() {
            first.push(self.command_item("breakwire"));
        }
        if net.is_some() {
            first.extend(self.whole_net_line().map(Some));
        }
        sections([
            corner.into_iter().collect(),
            cells,
            insert,
            remove,
            first,
            only([
                net.and_then(|net| leading("Net", self.lines_of_net(net))),
                self.leading_to("Select", SELECT),
                leading("Arrange", self.arrange_lines()),
                leading("Assembly", self.usable_lines(ASSEMBLY)),
                self.library_line(),
                self.datasheet_line(),
            ]),
            self.lines(&["copy", "duplicate", "saveblock", "delete"]),
            self.last_lines(),
        ])
    }

    /// Lining up what is selected and the rest of what can be done to its places.
    pub(super) fn arrange_lines(&self) -> Lines {
        let group = if self.is_group() { "group" } else { "ungroup" };
        // Only one of these two fits, and redrawing symbols needs symbols.
        let is_meant = |id: &&&str| **id != group && (**id != "arrange" || self.has_symbols_to_arrange());
        let groups = ARRANGE.split(|id| id.is_empty());
        sections(groups.map(|ids| {
            let lines = ids.iter().filter(is_meant).filter_map(|id| self.item_here(id));
            lines.filter(MenuLine::can_be_used).map(Some).collect()
        }))
    }

    pub(super) fn whole_net_line(&self) -> Option<MenuLine> {
        let line = self.command_item("wholenet")?.named("Select whole net");
        line.can_be_used().then_some(line)
    }
}

/// The lines there are.
pub(super) fn only<const N: usize>(lines: [Option<MenuLine>; N]) -> Lines {
    lines.into_iter().flatten().map(Some).collect()
}
