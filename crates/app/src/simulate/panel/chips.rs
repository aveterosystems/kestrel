//! The chips of the parts that give off heat: what their data sheets say, and how warm they get.

use ecad_sim::Heat;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{
        BodyFigure, Figure,
        figures::give_or_take,
        panel::{names_of, remark, surroundings::in_a_row},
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
        let names: Vec<String> = parts.iter().map(|p| self.part_reference(*p)).collect();
        let known = |p| self.body_figure(p, BodyFigure::ToBoard).is_some();
        let (few, more) = self.first_few("chips", parts, known, cx);
        let mut body: Vec<AnyElement> = vec![];
        for part in few {
            body.push(self.chip_figures(part, heat, stale, window, cx));
        }
        body.extend(more);
        let about = "Enter θJB from the data sheet, or θJC(bottom) for a part with a thermal pad, to get the \
            chip temperature.";
        body.push(remark(about, &self.theme));
        let note = self.when_shut("Chips", |_| names_of(&names));
        Some(self.section("Chips", note, body, window, cx))
    }

    /// One chip. Without the way to the board only its height counts, and that only in moving air or under a heatsink.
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
        let by_height = self.simulation.setup.air.speed > 0. || self.sink_on(part).is_some();
        for (which, short, long) in FIGURES {
            if !(known || which == BodyFigure::ToBoard || by_height && which == BodyFigure::Height) {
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
                let within = found.body_within * (celsius - ambient);
                let words = format!("{} °C", give_or_take(celsius, within));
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
