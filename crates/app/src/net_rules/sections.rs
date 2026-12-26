//! The parts of the panel with what nets ask for. Only the first is open to begin with.

use ecad_model::NetId;
use gpui::{AnyElement, Context, Window};

use super::{
    figures::{CLEARANCE, FigureRow, LENGTH, MOST_VIAS, NECK, PRIORITY, SPOKES, TRACK, VIA, VIA_HOLE},
    shown::{LOOPS, PADS, Shown, TOPOLOGY},
};
use crate::{widgets::rows::text, workspace::Workspace};

impl Workspace {
    /// All that nets can ask for themselves. Nothing without a board, or for copper without a net.
    pub(crate) fn net_rule_sections(
        &mut self,
        nets: &[NetId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let all = self.design.board.nets.len();
        let nets = nets.iter().copied();
        let nets = nets.filter(|net| *net != NetId::NONE && (net.0 as usize) < all);
        let nets: Vec<NetId> = nets.collect();
        if nets.is_empty() || !self.design.has_board {
            return vec![];
        }
        let shown = match self.shown_net_rules(&nets) {
            Ok(shown) => shown,
            Err(why) => return vec![self.section("Net rules", "", vec![text(why)], window, cx)],
        };
        vec![
            self.sizes_section(&nets, &shown, window, cx),
            self.lengths_section(&nets, &shown, window, cx),
            self.joins_section(&nets, &shown, window, cx),
            self.routing_section(&nets, &shown, window, cx),
        ]
    }

    fn sizes_section(
        &mut self,
        nets: &[NetId],
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = vec![self.box_titles(["Min", "Usual", "Max"].map(String::from))];
        let rows = [&TRACK, &VIA, &VIA_HOLE, &CLEARANCE];
        body.extend(rows.map(|row| self.net_figures(row, nets, shown, window, cx)));
        body.push(self.net_layers_row(nets, shown, cx));
        body.push(self.command_link("rules", "All rules", cx));
        self.section("Net rules", self.unit().name(), body, window, cx)
    }

    fn lengths_section(
        &mut self,
        nets: &[NetId],
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = vec![self.box_titles(self.in_unit(["Min", "Max"]))];
        body.extend([&LENGTH, &MOST_VIAS].map(|row| self.net_figures(row, nets, shown, window, cx)));
        let note = shown.count(&[LENGTH.name, MOST_VIAS.name]);
        self.section("Length and vias", note, body, window, cx)
    }

    fn joins_section(
        &mut self,
        nets: &[NetId],
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = vec![
            self.net_joins_row(nets, shown, cx),
            self.box_titles(self.in_unit(["Gap", "Width"])),
            self.net_figures(&SPOKES, nets, shown, window, cx),
        ];
        let note = shown.count(&[PADS, SPOKES.name]);
        self.section("Copper areas", note, body, window, cx)
    }

    fn routing_section(
        &mut self,
        nets: &[NetId],
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut figures = |this: &mut Self, row: &'static FigureRow| this.net_figures(row, nets, shown, window, cx);
        let (priority, neck) = (figures(self, &PRIORITY), figures(self, &NECK));
        let mut body = vec![
            self.net_loops_row(nets, shown, cx),
            self.net_topology_row(nets, shown, cx),
        ];
        body.extend(self.net_start_row(nets, shown, cx));
        body.extend([priority, self.box_titles(self.in_unit(["Width", "Longest"])), neck]);
        let note = shown.count(&[LOOPS, TOPOLOGY, PRIORITY.name, NECK.name]);
        self.section("Routing options", note, body, window, cx)
    }

    /// Titles of columns with the unit of what is in them.
    fn in_unit<const N: usize>(&self, titles: [&str; N]) -> [String; N] {
        titles.map(|title| format!("{title}, {}", self.unit().name()))
    }
}
