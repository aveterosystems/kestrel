//! A rule area or keep-out: where it is, what it keeps out and what is in it all the same.

use ecad_edit::{AreaSetting, Item};
use ecad_model::{LayerSet, Zone};
use gpui::{AnyElement, Context, Window};

use crate::workspace::Workspace;

impl Workspace {
    /// The number of the rule area, if that is all that is selected.
    pub(super) fn only_rule_area(&self, things: &[Item]) -> Option<usize> {
        let [Item::Zone(n)] = things else { return None };
        let zone = self.design.board.zones.get(*n as usize)?;
        zone.keepout.is_some().then_some(*n as usize)
    }

    pub(super) fn rule_area_properties(
        &mut self,
        area: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let zone = self.design.board.zones[area].clone();
        let lock = if self.all_locked() { "Unlock" } else { "Lock" };
        let buttons = self.head_commands(&[("lock", lock), ("delete", "Delete")], cx);
        let copper: LayerSet = self.design.board.copper().collect();
        let everywhere = zone.layers == copper;
        let title = zone
            .name
            .as_deref()
            .unwrap_or(if everywhere { "Keep-out" } else { "Rule area" });
        let heading = self.heading(title.to_owned(), "Keep-out", buttons);
        let place = self.rule_area_place(&zone, copper, cx);
        let keepout = zone.keepout.unwrap_or_default();
        let forbids = |this: &mut Self, to, cx: &mut Context<Self>| this.set_areas(AreaSetting::Forbids(to), cx);
        let forbids = self.forbidden_switches(keepout, forbids, cx);
        let inside = self.in_rule_area(area);
        vec![
            heading,
            self.section("Layers", "", place, window, cx),
            self.section("Keeps out", "", vec![forbids, inside], window, cx),
        ]
    }

    /// The choice of one layer or all of them, and a switch for each.
    fn rule_area_place(&self, zone: &Zone, copper: LayerSet, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let one = zone.layers.iter().next().or(self.design.facts.copper.first().copied());
        let one: LayerSet = one.into_iter().collect();
        let choices = [("One layer", one), ("Every copper layer", copper)];
        let covers = self.area_chooser("Covers", &choices, zone.layers, AreaSetting::Layers, cx);
        vec![covers, self.area_layers(zone, cx)]
    }
}
