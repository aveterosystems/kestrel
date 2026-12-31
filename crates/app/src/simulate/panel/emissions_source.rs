//! The source of emissions on show: the current in it, which of that is guessed, the area it radiates with, and how
//! all of it was worked out.

use ecad_sim::emissions::{LOWEST, cable_allowed};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    simulate::{Figure, emissions::Kind, fields::figure_of, hertz_text, margin_text, panel::remark},
    widgets::rows::{pairs, row},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn emitter_figures(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let emitter = self.simulation.emitters.chosen()?;
        let theme = self.theme.clone();
        if emitter.kind == Kind::Cable {
            let limit = self.simulation.setup.emissions.limit();
            let metres = self.simulation.setup.emissions.cable;
            let allowed = match cable_allowed(metres, LOWEST, &limit) {
                Some(amps) => format!("{} µA at 30 MHz", figure_of(amps * 1e6)),
                None => "Not worked out: the cable is a quarter wavelength or longer".to_owned(),
            };
            let rows = vec![
                row("Common mode", "Not estimated"),
                row("Limit allows", allowed),
                row("Method", "1.26·10⁻⁶ f L I / r, Ott 2009"),
            ];
            let words = "What drives a cable's common-mode current isn't known from the layout, so it isn't estimated. \
                         The limit allows this much on the whole cable, as a current probe round it reads.";
            let body = vec![pairs(&theme, rows), remark(words, &theme)];
            return Some(self.section("Cable", "", body, window, cx));
        }
        let said = self.simulation.setup.emissions.said(&emitter.of);
        let wave = said.over(&emitter.guess);
        let fields = [
            (Figure::EmitHertz, "Frequency, MHz", said.hertz, 1e-6),
            (Figure::EmitRise, "Rise, ns", said.rise, 1e9),
            (Figure::EmitDuty, "Duty, %", said.duty, 100.),
            (Figure::EmitAmps, "Current, A", said.amps, 1.),
        ];
        let guessed = [
            ("Frequency", hertz_text(wave.hertz)),
            ("Rise", format!("{} ns", figure_of(wave.rise * 1e9))),
            ("Duty", format!("{:.0} %", wave.duty * 100.)),
            ("Current", format!("{} A", figure_of(wave.amps))),
        ];
        let from = emitter.from.clone();
        let result = emitter.result().cloned();
        let seconds = emitter.answer.as_ref().and_then(|a| a.as_ref().ok()).map(|a| a.seconds);
        let worst = emitter.worst();
        let name = emitter.name.clone();
        let mut facts = vec![];
        for (what, label, value, by) in fields {
            let shown = move |_: &Self| value.map_or(String::new(), |v| figure_of(v * by));
            let typed = self.figure_field(what, format!("{label} of {name}"), shown, window, cx);
            facts.push((label.into(), typed.w(px(76.)).into_any_element()));
        }
        let mut sources = vec![];
        let values = [said.hertz, said.rise, said.duty, said.amps];
        for (((label, value), from), said) in guessed.into_iter().zip(from).zip(values) {
            if said.is_none() {
                sources.push(row(label, format!("{value}, {from}")));
            }
        }
        if let Some(result) = &result {
            let area = format!(
                "{} mm² ± {:.0} %",
                figure_of(result.area * 1e6),
                result.area_error * 100.
            );
            sources.push(row("Area", area));
        }
        if let Some(worst) = worst {
            let at = format!(
                "{} at {}, {:.1} dBµV/m",
                margin_text(worst.margin),
                hertz_text(worst.hertz),
                worst.field
            );
            sources.push(row("Worst", at));
        }
        if let Some(seconds) = seconds {
            sources.push(row("Time", format!("{seconds:.1} s")));
        }
        let mut body = vec![pairs(&theme, facts)];
        body.push(div().mt(px(6.)).child(pairs(&theme, sources)).into_any_element());
        if let Some(problem) = wave.problem() {
            body.push(remark(problem, &theme));
        }
        Some(self.section("Source", "", body, window, cx))
    }

    pub(super) fn emission_method(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let facts = vec![
            row("Loop", "1.316·10⁻¹⁴ f² A I / r, Paul 2006"),
            row("Area", "Magnetic moment on the real copper"),
            row("Spectrum", "Trapezoid envelope, Paul 2006"),
            row("Floor", "Up to +6 dB, Ott 2009"),
            row("Limits", "CISPR 32:2015, FCC §15.109"),
            row("Detector", "Quasi-peak; same as peak for a clock"),
        ];
        let words = [
            "An estimate to rank sources and see roughly how far from the limit they are, not a prediction of the test. \
             It hasn't been checked against a measured board.",
            "Each harmonic is taken as high as the envelope, and the loop as seen broadside. The inside of parts, \
             cables, the board's own resonances and coupling between sources aren't included.",
        ];
        let theme = self.theme.clone();
        let body = std::iter::once(pairs(&theme, facts)).chain(words.map(|w| {
            let line = div().mt(px(6.)).text_color(theme.ink2).child(w);
            line.into_any_element()
        }));
        self.section("Method", "", body.collect(), window, cx)
    }
}
