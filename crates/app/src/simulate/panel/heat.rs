//! Temperatures: the parts that give off heat.

use ecad_actions::loads::Subject;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use crate::{
    simulate::{Figure, fields::figure_of, figures::give_or_take, panel::remark},
    widgets::rows::{cells, grey},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn heat_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let heat = self.simulation.heat.as_ref();
        let stale = heat.is_some_and(|a| self.simulation.is_old(a, &self.design));
        let heat = heat.and_then(|a| a.results.heat.clone());
        let all = self.warm_parts();
        let titles = [(0., "Part"), (-62., "°C"), (70., "Watts")];
        let titles = titles.map(|(wide, name)| (wide, grey(name, &theme)));
        let mut table = vec![cells(titles.into()).into_any_element()];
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
            let typed = self.figure_field(Figure::Watts(p), format!("Power of {name}"), value, window, cx);
            let known = heat.as_ref().and_then(|h| h.parts.iter().find(|r| r.part == name));
            let warm = known.map_or("–".to_owned(), |r| give_or_take(r.hottest, r.within));
            let warm = div().when(stale, |s| s.opacity(0.5)).child(warm);
            table.push(self.result_part_line(p, warm.into_any_element(), typed, cx));
            table.extend(self.where_from(Subject::Heat(name), cx));
        }
        table.extend(more);
        table.push(remark("Click a part on the board to add it.", &theme));
        let watts = |v: f64| format!("{} W", figure_of(v));
        let total = heat
            .as_ref()
            .map_or(String::new(), |h| watts(h.from_parts + h.from_copper));
        let mut out = vec![self.section("Heat sources", total, table, window, cx)];
        out.push(self.measured_section(window, cx));
        out.extend(self.chips_section(heat.as_deref(), stale, window, cx));
        out.extend(self.heatsinks_section(heat.as_deref(), stale, window, cx));
        out.push(self.cables_section(window, cx));
        let from_copper = heat.map(|h| watts(h.from_copper));
        out.push(self.surroundings_section(from_copper, window, cx));
        out.extend(self.copper_section(window, cx));
        out
    }
}
