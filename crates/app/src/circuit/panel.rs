//! The circuit in the Simulation panel: the four analyses to choose from, the settings of the one
//! chosen, Run, and what it found: the figures of an operating point, or the plots of the signals
//! chosen with the cursor's reading.

use ecad_spice::{Analysis, NO_NGSPICE, engineering, run::ngspice};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::Ran;
use crate::{
    widgets::{
        Seg, choice, main_button,
        rows::{cells, pairs, text},
        seg, tick,
    },
    workspace::Workspace,
};

impl Workspace {
    /// Everything about the circuit in the panel.
    pub(crate) fn circuit_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.circuit_follows_project();
        let theme = self.theme.clone();
        let names = Analysis::NAMES.iter().map(|n| choice(*n)).collect();
        let pick = seg(
            "circuit analyses",
            Seg::Wide,
            names,
            Some(self.circuit.chosen),
            &theme,
            cx,
            |this, i, _, cx| {
                this.circuit.chosen = i;
                cx.notify();
            },
        );
        let pad = |body: AnyElement| div().px(px(14.)).pb(px(8.)).child(body).into_any_element();
        let mut out = vec![div().px(px(10.)).pb(px(10.)).child(pick).into_any_element()];
        let words = |colour, words: String| div().text_color(colour).child(words).into_any_element();
        if let Some(why) = &self.circuit.unread {
            out.push(pad(words(theme.err, format!("{why} Settings here won't be saved."))));
        }
        let settings = self.circuit_settings(window, cx);
        out.push(div().px(px(14.)).children(settings).into_any_element());
        let refused = self.circuit.analysis().command().err();
        if let Some(why) = &refused {
            out.push(pad(words(theme.err, why.clone())));
        }
        let missing = ngspice().is_none();
        let can_run = refused.is_none() && !missing && !self.circuit.is_running();
        let name = if self.circuit.is_running() { "Running…" } else { "Run" };
        let run = main_button("run circuit", name, &theme)
            .when(!can_run, |s| s.opacity(0.5))
            .when(can_run, |s| {
                s.on_click(cx.listener(|this, _, _, cx| this.run_circuit(cx)))
            });
        out.push(pad(run.into_any_element()));
        if missing {
            out.push(pad(words(theme.ink3, NO_NGSPICE.into())));
        }
        if let Some(why) = &self.circuit.failed {
            out.push(pad(words(theme.err, why.clone())));
        }
        let ran = self
            .circuit
            .ran
            .clone()
            .filter(|ran| ran.analysis.index() == self.circuit.chosen);
        if let Some(ran) = ran {
            out.extend(self.circuit_found(&ran, window, cx));
        }
        out
    }

    /// What one run found.
    fn circuit_found(&mut self, ran: &Ran, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let mut out = vec![];
        if !ran.problems.is_empty() {
            let problems = ran
                .problems
                .iter()
                .map(|p| div().mb(px(6.)).child(p.clone()).into_any_element());
            out.push(self.section("Model problems", "", problems.collect(), window, cx));
        }
        let plots = self.circuit_plots(ran);
        if plots.is_empty() {
            let shown = ran
                .signals
                .iter()
                .zip(&ran.results.vectors)
                .filter(|(signal, _)| of_the_schematic(signal));
            let lines = shown.map(|(signal, vector)| {
                let unit = if vector.unit == "current" { "A" } else { "V" };
                let value = vector.values.first().map_or("–".into(), |v| engineering(*v, unit));
                let name = div().text_color(theme.ink3).child(signal.clone()).into_any_element();
                cells(vec![(0., name), (-80., text(value))]).into_any_element()
            });
            out.push(self.section("Operating point", "", lines.collect(), window, cx));
            return out;
        }
        let mut charts = vec![div().pt(px(2.)).child(self.plot_legend(&plots[0])).into_any_element()];
        let cursor = self.circuit.cursor;
        let readings = cursor.map(|c| {
            plots
                .iter()
                .map(|p| {
                    (
                        p.read(c),
                        p.y_unit,
                        p.x_unit,
                        p.traces.iter().map(|t| t.0.clone()).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        });
        for (id, plot) in plots.into_iter().enumerate() {
            charts.push(self.plot_view(id, plot, cx));
        }
        if let Some(readings) = readings {
            for ((x, values), y_unit, x_unit, names) in readings {
                let at = pairs(&theme, vec![(SharedString::from("At"), text(engineering(x, x_unit)))]);
                // Names of nets can be long, so each stands in what is left of the line, cut short if need be.
                let lines = names.into_iter().zip(values).map(|(name, v)| {
                    let name = div().text_color(theme.ink3).child(name).into_any_element();
                    cells(vec![(0., name), (-80., text(engineering(v, y_unit)))])
                });
                charts.push(div().pt(px(4.)).child(at).children(lines).into_any_element());
            }
        } else {
            let hint = div()
                .pt(px(4.))
                .text_color(theme.ink3)
                .child("Press on a plot to read it.");
            charts.push(hint.into_any_element());
        }
        out.push(self.section("Plot", "", charts, window, cx));
        out.push(self.section("Signals", "", self.signal_ticks(ran, cx), window, cx));
        out
    }

    /// A switch for each signal found, which plots it.
    fn signal_ticks(&self, ran: &Ran, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let at = ran.analysis.index();
        let ticks = ran
            .signals
            .iter()
            .enumerate()
            .filter(|(_, signal)| of_the_schematic(signal))
            .map(|(n, signal)| {
                let on = self.circuit.plotted[at].contains(signal);
                let name = signal.clone();
                tick(("signal", n), signal.clone(), on, &self.theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let plotted = &mut this.circuit.plotted[at];
                        match plotted.iter().position(|s| *s == name) {
                            Some(place) => _ = plotted.remove(place),
                            None => plotted.push(name.clone()),
                        }
                        if let Err(why) = this.save_circuit_setup(at) {
                            this.flash(why, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            });
        ticks.collect()
    }
}

/// Whether a signal is of a net or part of the schematic. Those with a dot are inside a model.
pub(super) fn of_the_schematic(signal: &str) -> bool {
    !signal.contains('.')
}
