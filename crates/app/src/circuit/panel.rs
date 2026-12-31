//! The circuit in the Simulation panel: the five analyses to choose from, the settings of the one
//! chosen, Run, and what it found: the figures of an operating point, or the plots of the signals
//! chosen with the cursor's reading.

use ecad_spice::{Analysis, NO_NGSPICE, STOPPED, engineering, run::ngspice, runs::spread};
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::{Ran, Way};
use crate::{
    theme::Theme,
    widgets::{
        Choice, Seg, main_button,
        rows::{cells, pairs, text},
        seg, tick, tip,
    },
    workspace::Workspace,
};

/// The names of the analyses on their buttons, in the order of [`Analysis::NAMES`].
const SHORT: [&str; 5] = ["OP", "DC", "AC", "Tran", "Noise"];

impl Workspace {
    /// Everything about the circuit in the panel.
    pub(crate) fn circuit_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.circuit_follows_project();
        let theme = self.theme.clone();
        // Short, as the board's analyses are, so all five fit at the panel's narrowest; the tip says it in full.
        let names = SHORT
            .iter()
            .zip(Analysis::NAMES)
            .map(|(short, name)| Choice {
                name: (*short).into(),
                tip: Some((name.into(), String::new())),
            })
            .collect();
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
        let mut settings = self.circuit_settings(window, cx);
        settings.extend(self.way_settings(window, cx));
        out.push(div().px(px(14.)).children(settings).into_any_element());
        let refused = self
            .circuit
            .analysis()
            .command()
            .err()
            .or_else(|| self.circuit.ways.refused());
        if let Some(why) = &refused {
            out.push(pad(words(theme.err, why.clone())));
        }
        let missing = ngspice().is_none();
        let running = self.circuit.is_running();
        let can_run = refused.is_none() && !missing;
        let run = match running {
            // The same button stops it, as Run checks does.
            true => {
                main_button("run circuit", "Stop", &theme).on_click(cx.listener(|this, _, _, cx| this.stop_circuit(cx)))
            }
            false => main_button("run circuit", "Run", &theme)
                .when(!can_run, |s| s.opacity(0.5))
                .when(can_run, |s| {
                    s.on_click(cx.listener(|this, _, _, cx| this.run_circuit(cx)))
                }),
        };
        let far = self.circuit.progress().map(|(done, count)| {
            div()
                .text_color(theme.ink3)
                .child(format!("Run {} of {count}", (done + 1).min(count)))
        });
        let run = div().flex().items_center().gap(px(10.)).child(run).children(far);
        out.push(pad(run.into_any_element()));
        let tuners = self.tuners(window, cx);
        out.push(self.section("Tune", "", vec![div().children(tuners).into_any_element()], window, cx));
        if missing {
            out.push(pad(words(theme.ink3, NO_NGSPICE.into())));
        }
        if let Some(why) = &self.circuit.failed {
            let colour = if why == STOPPED { theme.ink3 } else { theme.err };
            out.push(pad(words(colour, why.clone())));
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
        let is_spread = matches!(ran.way, Way::MonteCarlo | Way::WorstCase);
        if !ran.found.varied.is_empty() {
            out.push(self.section("Varied", "", varied(ran), window, cx));
        }
        if plots.is_empty() && is_spread {
            out.push(self.section("Spread", "", self.circuit_spreads(ran, &plots), window, cx));
            out.push(self.section("Signals", "", self.signal_ticks(ran, cx), window, cx));
            return out;
        }
        if plots.is_empty() {
            let shown = ran
                .signals
                .iter()
                .zip(&ran.results().vectors)
                .filter(|(signal, _)| of_the_schematic(signal));
            let lines = shown.enumerate().map(|(n, (signal, vector))| {
                let unit = if vector.unit == "current" { "A" } else { "V" };
                let value = vector.values.first().map_or("–".into(), |v| engineering(*v, unit));
                let name = signal_name(("op signal", n), signal.clone(), &theme);
                cells(vec![(0., name), (-80., text(value))]).into_any_element()
            });
            out.push(self.section("Operating point", "", lines.collect(), window, cx));
            return out;
        }
        let mut charts = vec![div().pt(px(2.)).child(self.plot_legend(&plots)).into_any_element()];
        let cursor = self.circuit.cursor;
        let readings = cursor.map(|c| {
            plots
                .iter()
                .map(|p| (p.read(c), p.y_unit, p.x_unit))
                .collect::<Vec<_>>()
        });
        let spreads = match is_spread {
            true => self.circuit_spreads(ran, &plots),
            false => vec![],
        };
        for (id, plot) in plots.into_iter().enumerate() {
            charts.push(self.plot_view(("circuit plot", id), plot, |this| &mut this.circuit.cursor, cx));
        }
        if let Some(readings) = readings {
            for ((x, values), y_unit, x_unit) in readings {
                let at = pairs(&theme, vec![(SharedString::from("At"), text(engineering(x, x_unit)))]);
                // Names of nets can be long, so each stands in what is left of the line, cut short if need be.
                let lines = values.into_iter().enumerate().map(|(n, (name, v))| {
                    let name = signal_name(("read signal", n), name, &theme);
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
        if !spreads.is_empty() {
            out.push(self.section("Spread", "", spreads, window, cx));
        }
        if !ran.results().totals.is_empty() {
            out.push(self.section("Over the band", "", noise_totals(ran), window, cx));
        }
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

/// The noise of a noise analysis over its whole band, at the output and referred to the input, for
/// each run of a sweep. Many runs give the lowest and highest.
fn noise_totals(ran: &Ran) -> Vec<AnyElement> {
    let mut rows = vec![];
    for (at, total) in ran.results().totals.iter().enumerate() {
        let name = match total.name.as_str() {
            "onoise_total" => "Output noise",
            "inoise_total" => "Input-referred noise",
            other => other,
        };
        let unit = if total.unit.starts_with("current") { "A" } else { "V" };
        let each: Vec<f64> = ran
            .found
            .runs
            .iter()
            .filter_map(|r| r.totals.get(at)?.values.first().copied())
            .collect();
        let row = |label: String, value: String| cells(vec![(0., text(label)), (-80., text(value))]).into_any_element();
        match (ran.way, spread(&each)) {
            (Way::Once, _) | (_, None) => rows.push(row(
                name.into(),
                each.first().map_or("–".into(), |v| engineering(*v, unit)),
            )),
            (Way::Sweep, _) => {
                rows.push(div().pt(px(4.)).child(name.to_owned()).into_any_element());
                for (label, value) in ran.found.labels.iter().zip(&each) {
                    rows.push(row(label.clone(), engineering(*value, unit)));
                }
            }
            (_, Some(found)) => {
                let range = format!(
                    "{} to {}",
                    engineering(found.lowest, unit),
                    engineering(found.highest, unit)
                );
                rows.push(row(name.into(), range));
            }
        }
    }
    rows
}

/// The parts Monte Carlo or worst case varied, each with its tolerance.
fn varied(ran: &Ran) -> Vec<AnyElement> {
    let rows = ran.found.varied.iter().map(|v| {
        let around = match v.part.unit {
            "" => format!("{:.3} ± {:.3}", v.part.value, v.tolerance),
            unit => format!(
                "{} ± {}",
                engineering(v.part.value, unit),
                engineering(v.tolerance, unit)
            ),
        };
        cells(vec![(0., text(v.part.reference.clone())), (-120., text(around))]).into_any_element()
    });
    rows.collect()
}

/// A signal's name on one line, cut short if need be, in full when the pointer is on it.
fn signal_name(id: impl Into<ElementId>, name: String, theme: &Theme) -> AnyElement {
    let whole = tip(theme, name.clone(), String::new());
    div()
        .id(id)
        .truncate()
        .text_color(theme.ink3)
        .tooltip(whole)
        .child(name)
        .into_any_element()
}

/// Whether a signal is of a net or part of the schematic. ngspice names those inside a model with
/// a dot for nodes, `V(xu1.4)`, and a colon for currents, `I(xu1:45)`.
pub(super) fn of_the_schematic(signal: &str) -> bool {
    !signal.contains(['.', ':'])
}
