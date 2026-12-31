//! Emissions: the worst source in one figure, the limit, the spectrum against it, and the sources ranked. The figures of
//! the source on show and how it was all worked out are in `emissions_source`.

use std::sync::Arc;

use ecad_sim::emissions::{Class, Standard};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    circuit::{Plot, Trace},
    panels::section::list_line,
    simulate::{Figure, emissions::Kind, field_text, hertz_text, margin_text, panel::remark},
    widgets::{
        Seg, choice, icons,
        rows::{pairs, row},
        seg,
    },
    workspace::Workspace,
};

impl Workspace {
    /// The worst source in one figure, or why there is none.
    pub(super) fn emission_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let emitters = &self.simulation.emitters;
        let Some(all) = &emitters.found else {
            return self.heading("Solving…", "Finding the loops.", vec![]);
        };
        if all.is_empty() {
            let about = "No switching converter, fast signal or connector found.";
            return self.heading("No sources", about, vec![]);
        }
        let limit = self.limit_name();
        let worst = emitters.ranked().into_iter().find_map(|i| Some((i, all[i].worst()?)));
        let Some((which, worst)) = worst else {
            let about = format!("{}.", emitters.step.unwrap_or("Nothing could be worked out"));
            return self.heading("Solving…", about, vec![]);
        };
        let name = all[which].name.clone();
        let go = self.head_button("go", "Go to it", icons::action("go", false));
        let go = go.on_click(cx.listener(move |this, _, _, cx| this.show_emitter(which, cx)));
        let title = format!("{} at {}", margin_text(worst.margin), hertz_text(worst.hertz));
        let mut about = match worst.margin < 0. {
            true => format!("{name} is estimated over the {limit} limit. Make its loop smaller or its edges slower."),
            false => format!("{name} comes closest to the {limit} limit."),
        };
        if self.simulation.setup.emissions.said(&all[which].of).is_guessed() {
            about.push_str(" Part of its current is guessed: enter it under Source.");
        }
        if all.iter().any(|emitter| emitter.kind == Kind::Cable) {
            about.push_str(" Cables aren't estimated, and often radiate the most.");
        }
        self.heading(title, about, vec![go])
    }

    pub(super) fn emission_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.emission_limit(window, cx)];
        out.extend(self.emission_spectrum(window, cx));
        let order = self.simulation.emitters.ranked();
        if !order.is_empty() {
            let rows = order.into_iter().filter_map(|i| self.emitter_line(i, cx)).collect();
            out.push(self.section("Sources", "", vec![Self::wide_rows(rows)], window, cx));
        }
        out.extend(self.emitter_figures(window, cx));
        out.extend(self.emission_air(window, cx));
        out.push(self.emission_method(window, cx));
        out
    }

    /// Such as "CISPR 32 Class B at 3 m".
    pub(super) fn limit_name(&self) -> String {
        let said = &self.simulation.setup.emissions;
        let standard = match said.standard {
            Standard::Cispr32 => "CISPR 32",
            Standard::Fcc15 => "FCC",
        };
        let class = if said.class == Class::A { "A" } else { "B" };
        format!("{standard} Class {class} at {} m", said.metres)
    }

    fn emission_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let said = self.simulation.setup.emissions.clone();
        let theme = self.theme.clone();
        let standard = seg(
            "emission standard",
            Seg::Wide,
            vec![choice("CISPR 32"), choice("FCC Part 15")],
            Some(usize::from(said.standard == Standard::Fcc15)),
            &theme,
            cx,
            |this, i, _, cx| {
                let standard = if i == 0 { Standard::Cispr32 } else { Standard::Fcc15 };
                this.change_emissions(cx, move |e| e.standard = standard);
            },
        );
        let class = seg(
            "emission class",
            Seg::Wide,
            vec![choice("Class A"), choice("Class B")],
            Some(usize::from(said.class == Class::B)),
            &theme,
            cx,
            |this, i, _, cx| this.change_emissions(cx, move |e| e.class = if i == 0 { Class::A } else { Class::B }),
        );
        let distance = seg(
            "emission distance",
            Seg::Wide,
            vec![choice("3 m"), choice("10 m")],
            Some(usize::from(said.metres > 6.5)),
            &theme,
            cx,
            |this, i, _, cx| this.change_emissions(cx, move |e| e.metres = if i == 0 { 3. } else { 10. }),
        );
        let shown = move |_: &Self| crate::simulate::fields::figure_of(said.cable);
        let cable = self.figure_field(Figure::CableLength, "Cable length", shown, window, cx);
        let gap = |child: Stateful<Div>| div().pb(px(6.)).child(child).into_any_element();
        let body = vec![
            gap(standard),
            gap(class),
            gap(distance),
            pairs(&theme, vec![("Cable, m".into(), cable.w(px(76.)).into_any_element())]),
        ];
        self.section("Limit", "", body, window, cx)
    }

    /// Changes what emissions are judged against, and judges again.
    fn change_emissions(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut ecad_sim::Emitting) + 'static) {
        self.change_setup(cx, |s| change(&mut s.setup.emissions));
        self.emissions_follow_figures();
        self.paint_results(cx);
        cx.notify();
    }

    fn emission_spectrum(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let emitter = self.simulation.emitters.chosen()?;
        let spectrum = emitter.spectrum.as_ref()?;
        let limit = self.simulation.setup.emissions.limit();
        let limits: Vec<f64> = spectrum
            .hertz
            .iter()
            .map(|f| limit.at(*f).unwrap_or(f64::NAN))
            .collect();
        let colours = self.trace_palette();
        let hertz = Arc::new(spectrum.hertz.clone());
        let trace = |name: String, colour, values| Trace {
            legend: Some(name.clone()),
            name,
            colour,
            x: hertz.clone(),
            values,
            wide: 1.6,
            read: true,
        };
        let plot = Plot {
            log: true,
            x_unit: "Hz",
            y_unit: "dBµV/m",
            traces: vec![
                trace(emitter.name.clone(), colours[0], spectrum.field.clone()),
                trace(self.limit_name(), self.theme.err, limits),
            ],
            cursor: self.simulation.emitters.cursor,
            note: None,
        };
        let theme = self.theme.clone();
        let reading = self.simulation.emitters.cursor.map(|c| plot.read(c));
        let small_below = spectrum.small_below;
        let mut body = vec![
            div()
                .pt(px(2.))
                .child(self.plot_legend(std::slice::from_ref(&plot)))
                .into_any_element(),
            self.plot_view(
                ("emission plot", 0),
                plot,
                |this| &mut this.simulation.emitters.cursor,
                cx,
            ),
        ];
        body.push(match reading {
            Some((hertz, values)) => {
                let field = values.first().map_or(f64::NAN, |v| v.1);
                let level = values.get(1).map_or(f64::NAN, |v| v.1);
                let mut rows = vec![row("At", hertz_text(hertz))];
                if field.is_finite() {
                    rows.push(row("Field", field_text(field)));
                    rows.push(row("Margin", margin_text(level - field)));
                }
                rows.push(row("Limit", format!("{}, quasi-peak", field_text(level))));
                pairs(&theme, rows)
            }
            None => remark("Press on the plot to read it.", &theme),
        });
        let mut note =
            "The envelope over the harmonics of the source's current, broadside, with the floor of the test \
                        site doubling the field."
                .to_owned();
        if small_below < ecad_sim::emissions::HIGHEST {
            note.push_str(&format!(
                " Above {} the loop isn't small beside the wavelength, and it isn't judged.",
                hertz_text(small_below)
            ));
        }
        body.push(remark(note, &theme));
        Some(self.section("Spectrum", "", body, window, cx))
    }

    /// One source with its worst margin, which shows it.
    fn emitter_line(&self, which: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let emitters = &self.simulation.emitters;
        let emitter = emitters.found.as_ref()?.get(which)?;
        let small = match (&emitter.answer, emitter.worst()) {
            (_, Some(worst)) => format!("{} at {}", margin_text(worst.margin), hertz_text(worst.hertz)),
            _ if emitter.asked.is_none() => "Not estimated".to_owned(),
            (Some(Err(_)), _) => "Not solved".to_owned(),
            (Some(Ok(_)), None) => "Nothing in band".to_owned(),
            (None, _) => "…".to_owned(),
        };
        let on = emitters.chosen == which;
        let line = list_line(
            ("emitter", which),
            emitter.name.clone(),
            small,
            on,
            self.row_height(),
            &self.theme,
        );
        Some(
            line.when(on, |s| s.bg(self.theme.pick))
                .on_click(cx.listener(move |this, _, _, cx| this.show_emitter(which, cx))),
        )
    }
}
