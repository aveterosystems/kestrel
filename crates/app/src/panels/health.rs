//! The health panel: whether the design passes its checks, and what is left to route.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div};

use crate::{layout::Panel, panels::section::scroller, workspace::Workspace};

impl Workspace {
    pub(super) fn health_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut list = self.health_sections(window, cx);
        // The board's own properties say this already where they stand in for this panel.
        if self.design.has_board {
            let routing = self.routing_health(cx);
            list.insert(1, self.section("Routing", "", vec![routing], window, cx));
        }
        let scroll = self.scroll("health");
        let body = self.measure_panel(Panel::Health, div().flex().flex_col().children(list), cx);
        scroller("health", &scroll, body).into_any_element()
    }

    pub(super) fn health_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let say = |s: &'static str| div().text_color(theme.ink2).child(s).into_any_element();
        vec![
            self.section("Checks", "", vec![say("No checks have been run.")], window, cx),
            self.section("Simulation", "", self.results_health(cx), window, cx),
        ]
    }
}
