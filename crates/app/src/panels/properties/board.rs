//! The board itself: its size, what is wrong with it, how far it is, and its copper.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    checks::Set,
    widgets::rows::{pairs_two, row},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn board_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let design = self.drawn_design().clone();
        let unit = self.unit();
        let facts = &design.facts;
        let layers = format!("{} layers", facts.copper.len());
        let about = facts.size.map_or(layers.clone(), |(w, h)| {
            format!("{} × {}, {layers}", unit.show(w as f64, 1), unit.full(h as f64, 1))
        });
        let mut by = vec![(0., 0); facts.copper.len()];
        for n in &facts.nets {
            for (sum, b) in by.iter_mut().zip(&n.by_layer) {
                sum.0 += b.0;
                sum.1 += b.1;
            }
        }
        let mut out = vec![self.heading("Board", about, vec![])];
        out.push(self.checks_line(Set::Board, cx));
        let routing = pairs_two(
            &theme,
            vec![
                row("Nets", facts.net_list.len().to_string()),
                ("To route".into(), self.routing_link(cx)),
                row("Parts", facts.part_list.len().to_string()),
                row("Vias", design.board.vias.len().to_string()),
            ],
        );
        out.push(self.section("Routing", "", vec![routing], window, cx));
        let bars = self.layer_bars(&by);
        out.push(self.section("Copper by layer", unit.name(), vec![bars], window, cx));
        out.extend(self.part_names_section(window, cx));
        out.extend(self.nets_gone_section(window, cx));
        out.extend(self.page_sections(window, cx));
        let setup = self.command_link("setup", "Board setup", cx);
        out.push(div().px(px(14.)).pt(px(4.)).child(setup).into_any_element());
        out
    }
}
