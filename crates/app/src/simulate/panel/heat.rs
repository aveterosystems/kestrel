//! Temperatures: the parts that give off heat, and the air round the board.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    panels::properties::rows::{cells, pairs, row},
    simulate::{Figure, fields::figure_of},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn heat_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let grey = |s: &'static str| div().text_color(theme.ink3).child(s).into_any_element();
        let say = |s: String| div().mt(px(6.)).text_color(theme.ink3).child(s).into_any_element();
        let heat = self.simulation.heat.as_ref();
        let stale = heat.is_some_and(|a| a.setup != self.simulation.setup);
        let heat = heat.and_then(|a| a.results.heat.clone());
        let all = self.warm_parts();
        let mut table =
            vec![cells(vec![(0., grey("Part")), (-62., grey("°C")), (70., grey("Watts"))]).into_any_element()];
        let simulation = &self.simulation;
        let keep =
            |p| simulation.warm.contains(&p) || simulation.setup.parts.iter().any(|l| l.part == self.part_reference(p));
        let (all, more) = self.first_few("warm", all, keep, cx);
        for p in all {
            let name = self.part_reference(p);
            let part = name.clone();
            let value = move |this: &Self| {
                let l = this.simulation.setup.parts.iter().find(|l| l.part == part);
                l.map_or(String::new(), |l| l.watts.to_string())
            };
            let typed = self.figure_field(Figure::Watts(p), format!("Power {name} gives off"), value, window, cx);
            let known = heat.as_ref().and_then(|h| h.parts.iter().find(|r| r.part == name));
            let warm = known.map_or("–".to_owned(), |r| format!("{:.1}", r.hottest));
            let warm = div().when(stale, |s| s.opacity(0.5)).child(warm);
            table.push(self.result_part_line(p, warm.into_any_element(), typed, cx));
        }
        table.extend(more);
        table.push(say("Click a part on the board to add it.".into()));
        let watts = |v: f64| format!("{} W", figure_of(v));
        let total = heat
            .as_ref()
            .map_or(String::new(), |h| watts(h.from_parts + h.from_copper));
        let mut out = vec![self.section("Heat sources", total, table, window, cx)];
        let value = |this: &Self| this.simulation.setup.air.ambient_c.to_string();
        let air = self.figure_field(Figure::Air, "Air temperature", value, window, cx);
        let still = if self.simulation.setup.air.speed > 0. {
            "Moving air, both sides"
        } else {
            "Still air, both sides"
        };
        let mut facts = vec![
            ("Air, °C".into(), air.w(px(76.)).into_any_element()),
            row("Cooling", still),
        ];
        facts.extend(heat.map(|h| row("From copper", watts(h.from_copper))));
        out.push(self.section("Surroundings", "", vec![pairs(&theme, facts)], window, cx));
        out
    }
}
