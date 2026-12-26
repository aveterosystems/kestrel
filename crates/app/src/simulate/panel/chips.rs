//! The chips of the parts that give off heat: what their data sheets say, and how warm they get.

use ecad_sim::Heat;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{
        BodyFigure, Figure,
        figures::give_or_take,
        panel::{remark, surroundings::in_a_row},
    },
    widgets::{link, rows::pairs},
    workspace::Workspace,
};

const FIGURES: [(BodyFigure, &str, &str); 4] = [
    (BodyFigure::ToBoard, "To board, K/W", "K/W from the chip to the board"),
    (BodyFigure::ToTop, "To top, K/W", "K/W from the chip to the top"),
    (
        BodyFigure::Metal,
        "Metal, mm²",
        "Square millimetres of metal under the chip",
    ),
    (
        BodyFigure::Height,
        "Height, mm",
        "Height above the board in millimetres",
    ),
];

impl Workspace {
    /// Nothing before a part has a power.
    pub(super) fn chips_section(
        &mut self,
        heat: Option<&Heat>,
        stale: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let setup = &self.simulation.setup.parts;
        let parts = setup.iter().filter(|p| p.watts > 0.);
        let parts = parts.filter_map(|p| self.design.facts.part_of.get(&*p.part).copied());
        let parts: Vec<usize> = parts.collect();
        if parts.is_empty() {
            return None;
        }
        let known = |p| self.body_figure(p, BodyFigure::ToBoard).is_some();
        let (few, more) = self.first_few("chips", parts, known, cx);
        let mut body: Vec<AnyElement> = vec![];
        for part in few {
            body.push(self.chip_figures(part, heat, stale, window, cx));
        }
        body.extend(more);
        let about = "How warm the chip itself gets needs its thermal resistance to the board: θJB on the data sheet, or θJC(bottom) \
                     for a part with a metal pad under it.";
        body.push(remark(about, &self.theme));
        Some(self.section("Chips", "", body, window, cx))
    }

    /// One chip. Without the way to the board only its height counts, and that only in moving air.
    fn chip_figures(
        &mut self,
        part: usize,
        heat: Option<&Heat>,
        stale: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.part_reference(part);
        let title = link(("chip", part), name.clone(), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let known = self.body_figure(part, BodyFigure::ToBoard).is_some();
        let mut rows: Vec<(SharedString, AnyElement)> = vec![];
        let windy = self.simulation.setup.air.speed > 0.;
        for (which, short, long) in FIGURES {
            if !(known || which == BodyFigure::ToBoard || windy && which == BodyFigure::Height) {
                continue;
            }
            let value = move |this: &Self| this.body_figure(part, which).map_or(String::new(), |v| v.to_string());
            let label = format!("{long}, {name}");
            let field = self.figure_field(Figure::Body(part, which), label, value, window, cx);
            rows.push((short.into(), in_a_row(field)));
        }
        let ambient = self.simulation.setup.air.ambient_c;
        let found = heat.and_then(|h| h.parts.iter().find(|r| r.part == name));
        if let Some((found, true)) = found.map(|r| (r, known)) {
            let mut say = |what: &'static str, celsius: Option<f64>| {
                let Some(celsius) = celsius else { return };
                // As sure as of the board under it, in proportion.
                let share = (celsius - ambient) / (found.hottest - ambient).max(0.1);
                let words = format!("{} °C", give_or_take(celsius, found.within * share));
                let words = div().when(stale, |s| s.opacity(0.5)).child(words);
                rows.push((what.into(), words.into_any_element()));
            };
            say("Chip", found.junction);
            say("Top", found.top);
        }
        div()
            .mb(px(10.))
            .child(div().flex().child(title))
            .child(pairs(&self.theme, rows))
            .into_any_element()
    }
}
