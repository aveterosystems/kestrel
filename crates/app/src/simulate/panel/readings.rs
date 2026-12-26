//! What was measured on the real board, beside what is worked out for the same places.

use ecad_sim::{Heat, Measured};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{Answer, Figure, panel::remark},
    widgets::{
        chooser, icon_button, icons, link, opens,
        rows::{cells, grey},
        tick,
    },
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn measured_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let places = self.simulation.measured.clone();
        let as_set = self.measured_as_set();
        let mut body: Vec<AnyElement> = vec![];
        if !places.is_empty() {
            let titles = [(0., "Place"), (-82., "Calculated"), (60., "Reading"), (18., "")];
            body.push(cells(titles.map(|(wide, name)| (wide, grey(name, &theme))).into()).into_any_element());
        }
        for (row, of) in places.iter().enumerate() {
            body.extend(self.measured_line(row, of, window, cx));
        }
        if !self.simulation.setup.readings.is_empty() {
            let name = "Measured with these settings";
            let same = tick("measured as set", name, as_set, &theme)
                .on_click(cx.listener(move |this, _, _, cx| this.set_measured_as_set(!as_set, cx)));
            body.push(same.into_any_element());
        }
        body.push(if self.simulation.picking {
            let stop = link("stop picking", "Cancel", &theme).on_click(cx.listener(|this, _, _, cx| {
                this.simulation.picking = false;
                cx.notify();
            }));
            let words = remark("Click the point you measured.", &theme);
            // Only the word itself cancels, not the empty room beside it.
            let stop = div().flex().child(stop);
            div().child(words).child(stop).into_any_element()
        } else if as_set {
            self.place_adder(cx)
        } else {
            div().into_any_element()
        });
        let about = if !as_set {
            "Readings are kept as taken, so you can change the power, air or layout. Turn this on to add another."
        } else if self.simulation.setup.readings.is_empty() {
            "Enter a temperature measured on the real board to correct the others."
        } else {
            "Turn this off before changing the power, air or layout."
        };
        if !self.simulation.picking {
            body.push(remark(about, &theme));
        }
        let note = match self.simulation.setup.readings.len() {
            _ if !self.settings.layout.is_section_shut("Measured") => "°C".to_owned(),
            0 => "None".to_owned(),
            1 => "1 reading".to_owned(),
            count => format!("{count} readings"),
        };
        self.section("Measured", note, body, window, cx)
    }

    /// One place, and under it why its reading does not count, if so.
    fn measured_line(
        &mut self,
        row: usize,
        of: &Measured,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let name = self.measured_name(of);
        let value = move |this: &Self| this.reading_text(row);
        let typed = self.figure_field(
            Figure::Reading(row),
            format!("Temperature measured, {name}"),
            value,
            window,
            cx,
        );
        let answer = self.simulation.heat.as_ref();
        let stale = answer.is_some_and(|a| self.simulation.is_old(a, &self.design));
        let result = answer.and_then(|a| self.reading_result(a, of));
        let expected = match result {
            Some(r) => r.expected.as_ref().map(|e| e.celsius),
            None => answer.and_then(|a| self.worked_out(a, of)),
        };
        let expected = expected.map_or("–".to_owned(), |v| format!("{v:.0}"));
        let expected = div().when(stale, |s| s.opacity(0.5)).child(expected);
        let unused = result.filter(|r| !r.used && !stale).map(|r| match (&r.expected, of) {
            (None, _) => "Not used. No result for this place.".to_owned(),
            (_, Measured::Spot { .. }) => {
                "Not used, too far from the calculated value. Check the power, the air and where you measured."
                    .to_owned()
            }
            (_, Measured::Chip(part) | Measured::Top(part) | Measured::Board(part)) => format!(
                "Not used, too far from the calculated value. Check the power of {part}, the air and where you measured."
            ),
        });
        let place = of.clone();
        let title = link(("measured", row), name.clone(), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.show_measured(&place, cx)));
        let remove = icon_button(
            ("remove measured", row),
            format!("Remove, {name}"),
            icons::CLOSE,
            true,
            &self.theme,
        )
        .size(px(18.))
        .on_click(cx.listener(move |this, _, _, cx| this.remove_measured(row, cx)));
        let line = cells(vec![
            (0., title.into_any_element()),
            (-82., expected.into_any_element()),
            (60., typed.into_any_element()),
            (18., remove.into_any_element()),
        ]);
        let line = line.h(px(26.)).into_any_element();
        [line]
            .into_iter()
            .chain(unused.map(|w| remark(w, &self.theme)))
            .collect()
    }

    fn measured_name(&self, of: &Measured) -> String {
        match of {
            Measured::Chip(part) => format!("{part} chip"),
            Measured::Top(part) => format!("{part} top"),
            Measured::Board(part) => format!("Under {part}"),
            Measured::Spot { layer, at } => {
                let layer = self.design.board.layer(layer);
                self.near_part(*at, layer).replacen(" n", "N", 1)
            }
        }
    }

    /// The answer's own temperature of a place without a reading.
    fn worked_out(&self, answer: &Answer, of: &Measured) -> Option<f64> {
        let heat: &Heat = answer.results.heat.as_ref()?;
        let part = |name: &str| heat.parts.iter().find(|r| r.part == name);
        match of {
            Measured::Chip(name) => part(name)?.junction,
            Measured::Top(name) => part(name)?.top,
            Measured::Board(name) => part(name).map(|r| r.board),
            Measured::Spot { layer, at } => {
                let layer = self.design.board.layer(layer)?;
                heat.at(layer, *at)
            }
        }
    }

    fn show_measured(&mut self, of: &Measured, cx: &mut Context<Self>) {
        match of {
            Measured::Chip(part) | Measured::Top(part) | Measured::Board(part) => {
                if let Some(&part) = self.design.facts.part_of.get(&**part) {
                    self.show_part(part, cx);
                }
            }
            Measured::Spot { layer, at } => {
                let layer = self.design.board.layer(layer);
                self.go_to_place(*at, layer, cx);
            }
        }
    }

    /// Chooses a place to give a temperature.
    fn place_adder(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = chooser("add reading", "Add a reading", "Add a reading", &self.theme).h(px(21.));
        let button = opens(button, cx, |this, at, window, cx| {
            let places = this.can_be_measured().into_iter().map(|of| {
                Some(MenuLine::new(this.measured_name(&of), move |this: &mut Self, _, cx| {
                    this.add_measured(of.clone(), cx);
                }))
            });
            let mut list: Vec<_> = places.collect();
            if !list.is_empty() {
                list.push(None);
            }
            list.push(Some(MenuLine::new(
                "Point on the board…",
                |this: &mut Self, _, cx| {
                    this.simulation.picking = true;
                    cx.notify();
                },
            )));
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().mt(px(4.)).child(button).into_any_element()
    }
}
