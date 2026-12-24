//! The health panel: whether the design passes its checks, and what is left to route.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div};

use crate::{checks::Set, layout::Panel, panels::section::scroller, workspace::Workspace};

impl Workspace {
    pub(super) fn health_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut list = self.health_sections(window, cx);
        // The board's own properties say this already where they stand in for this panel.
        if self.design.has_board {
            let routing = self.routing_health(cx);
            // After the checks.
            list.insert(list.len() - 1, self.section("Routing", "", vec![routing], window, cx));
        }
        let scroll = self.scroll("health");
        let body = self.measure_panel(Panel::Health, div().flex().flex_col().children(list), cx);
        scroller("health", &scroll, body).into_any_element()
    }

    pub(super) fn health_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.checks_section(Set::Board, window, cx),
            self.checks_section(Set::Schematic, window, cx),
            self.section("Simulation", "", self.results_health(cx), window, cx),
        ]
    }
}
