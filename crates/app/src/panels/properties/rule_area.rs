//! A rule area or keep-out: where it is and what it keeps out.

use ecad_edit::{AreaSetting, Command, Item, Setting};
use ecad_model::{Keepout, LayerSet, Zone};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    widgets::rows::{pairs, row},
    widgets::tick,
    workspace::Workspace,
};

/// Where a switch is kept in what a rule area forbids.
type Field = fn(&mut Keepout) -> &mut bool;

/// What a rule area can keep out, with its name and where it is kept.
const FORBIDDEN: [(&str, Field); 5] = [
    ("Tracks", |k| &mut k.tracks),
    ("Vias", |k| &mut k.vias),
    ("Pads", |k| &mut k.pads),
    ("Copper areas", |k| &mut k.copper),
    ("Parts", |k| &mut k.footprints),
];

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
        let buttons = vec![
            self.command_button("lock", lock, cx),
            self.command_button("delete", "Delete", cx),
        ];
        let copper: LayerSet = self.design.board.copper().collect();
        let everywhere = zone.layers == copper;
        let title = zone
            .name
            .as_deref()
            .unwrap_or(if everywhere { "Keep-out" } else { "Rule area" });
        let heading = self.heading(title.to_owned(), "Keeps things out", buttons);
        let place = self.rule_area_place(&zone, copper, cx);
        let forbids = self.rule_area_ticks(zone.keepout.unwrap_or_default(), cx);
        vec![
            heading,
            self.section("Place", "", place, window, cx),
            self.section("Keeps out", "", vec![forbids], window, cx),
        ]
    }

    /// Its layers, and the choice of one or all of them.
    fn rule_area_place(&self, zone: &Zone, copper: LayerSet, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let names: Vec<&str> = zone.layers.iter().map(|l| self.design.layer_name(l)).collect();
        let one = zone.layers.iter().next().or(self.design.facts.copper.first().copied());
        let one: LayerSet = one.into_iter().collect();
        let choices = [("One layer", one), ("Every copper layer", copper)];
        let now = if zone.layers == copper { copper } else { zone.layers };
        let layers = self.area_chooser("Covers", &choices, now, AreaSetting::Layers, cx);
        let shown = row(if names.len() == 1 { "Layer" } else { "Layers" }, names.join(", "));
        vec![
            div().flex().mb(px(6.)).child(layers).into_any_element(),
            pairs(&self.theme, vec![shown]),
        ]
    }

    /// A switch for each thing it can keep out.
    fn rule_area_ticks(&self, keepout: Keepout, cx: &mut Context<Self>) -> AnyElement {
        let switches = FORBIDDEN.map(|(name, field)| {
            let mut flipped = keepout;
            let on = *field(&mut flipped);
            *field(&mut flipped) = !on;
            let to = Setting::Area(AreaSetting::Forbids(flipped));
            tick(name, name, on, &self.theme)
                .debug_selector(move || format!("keeps-out-{name}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let items = this.selection.things();
                    this.edit(&Command::Set { items, to: to.clone() }, cx);
                }))
        });
        div().flex().flex_col().children(switches).into_any_element()
    }
}
