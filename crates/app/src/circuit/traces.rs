//! The traces of what was found, chart by chart: one for each signal plotted, or for a sweep one
//! for each step, fainter at the first and stronger at the last. For Monte Carlo and worst case,
//! the lowest and highest of all runs at each point, over some of the runs drawn faintly. A sweep
//! of an operating point is plotted against the swept value.

use std::sync::Arc;

use ecad_spice::{Analysis, Results, Scale, Vector, runs::envelope};
use gpui::Hsla;

use super::{
    Ran, Way,
    axes::unwrap,
    plot::{Plot, Trace},
};
use crate::workspace::Workspace;

/// The most runs of Monte Carlo drawn under its envelope; more only cost time to draw.
const FAINT_RUNS: usize = 40;

/// One quantity of a signal, as its plot shows it.
type Quantity = fn(&Vector, usize) -> f64;

/// Whether a signal, by its vector name, is drawn on a chart.
type Belongs = &'static dyn Fn(&Results, &str) -> bool;

impl Workspace {
    /// The charts of what was found, with the signals plotted. None for an operating point that
    /// was run once, or by Monte Carlo or worst case.
    pub(super) fn circuit_plots(&self, ran: &Ran) -> Vec<Plot> {
        let chosen = self.chosen_signals(ran);
        let is_point = ran.results().scale.values.len() < 2;
        if is_point {
            return match ran.way {
                Way::Sweep => self.swept_points(ran, &chosen),
                _ => vec![],
            };
        }
        // Output and input-referred noise each get a chart, as they differ by the gain, often by decades.
        let groups: Vec<(&'static str, Quantity, Belongs)> = match ran.analysis {
            Analysis::Ac { .. } => vec![
                ("dB", Vector::decibels, &|_, _| true),
                ("°", Vector::phase, &|_, _| true),
            ],
            Analysis::Noise { .. } => vec![
                ("V/√Hz", value, &|_, name| name.starts_with("onoise")),
                ("V/√Hz", value, &|_, name| name.starts_with("inoise")),
            ],
            _ => vec![
                ("V", value, &|results, name| !is_current(results, name)),
                ("A", value, &|results, name| is_current(results, name)),
            ],
        };
        let mut plots = vec![];
        for (unit, quantity, belongs) in groups {
            let mine = chosen.iter().filter(|(name, ..)| belongs(ran.results(), name));
            let mut traces = vec![];
            for (name, signal, colour) in mine {
                let phase = unit == "°";
                traces.extend(self.traces_of(ran, name, signal, *colour, quantity, phase));
            }
            if !traces.is_empty() {
                plots.push(self.plot(ran, unit, x_unit(&ran.analysis), traces));
            }
        }
        plots
    }

    /// The vector name, KiCad name and colour of each signal plotted.
    pub(super) fn chosen_signals(&self, ran: &Ran) -> Vec<(String, String, Hsla)> {
        let colours = self.trace_palette();
        let plotted = &self.circuit.plotted[ran.analysis.index()];
        let names = ran.results().vectors.iter().map(|v| v.name.clone());
        let mut chosen: Vec<_> = names.zip(&ran.signals).filter(|(_, s)| plotted.contains(s)).collect();
        // By name, so a signal keeps its colour though ngspice orders its vectors differently between runs.
        chosen.sort_by(|a, b| a.1.cmp(b.1));
        let coloured = chosen
            .into_iter()
            .enumerate()
            .map(|(n, (name, signal))| (name, signal.clone(), colours[n % colours.len()]));
        coloured.collect()
    }

    fn traces_of(
        &self,
        ran: &Ran,
        name: &str,
        signal: &str,
        colour: Hsla,
        quantity: Quantity,
        phase: bool,
    ) -> Vec<Trace> {
        let runs: Vec<(Arc<Vec<f64>>, Vec<f64>)> = ran
            .found
            .runs
            .iter()
            .filter_map(|run| {
                Some((
                    Arc::new(run.scale.values.clone()),
                    series(run.vector(name)?, quantity, phase),
                ))
            })
            .collect();
        let trace = |name: String, colour: Hsla, (x, values): (Arc<Vec<f64>>, Vec<f64>), wide, read: bool| Trace {
            legend: read.then(|| name.clone()),
            name,
            colour,
            x,
            values,
            wide,
            read,
        };
        match ran.way {
            Way::Once => runs
                .into_iter()
                .map(|run| trace(signal.into(), colour, run, 1.6, true))
                .collect(),
            Way::Sweep => {
                let steps = runs.len().max(2) - 1;
                let labelled = runs.into_iter().zip(&ran.found.labels).enumerate();
                let each = labelled.map(|(at, (run, label))| {
                    let strength = 0.3 + 0.7 * at as f32 / steps as f32;
                    // The step first, so a long net name cut short in the readout still says which step it is.
                    let mut step = trace(format!("{label} {signal}"), colour.opacity(strength), run, 1.4, true);
                    step.legend = (at == steps).then(|| signal.to_owned());
                    step
                });
                each.collect()
            }
            Way::MonteCarlo | Way::WorstCase => {
                let Some(first) = runs.first().map(|r| r.0.clone()) else {
                    return vec![];
                };
                let pairs: Vec<(&[f64], &[f64])> = runs.iter().map(|(x, v)| (x.as_slice(), v.as_slice())).collect();
                let [low, high] = envelope(&first, &pairs);
                let faint = runs.iter().take(FAINT_RUNS).cloned();
                let mut traces: Vec<Trace> = faint
                    .map(|run| trace(String::new(), colour.opacity(0.18), run, 1., false))
                    .collect();
                let mut lowest = trace(format!("{signal} lowest"), colour, (first.clone(), low), 1.6, true);
                lowest.legend = Some(signal.to_owned());
                let mut highest = trace(format!("{signal} highest"), colour, (first, high), 1.6, true);
                highest.legend = None;
                traces.extend([lowest, highest]);
                traces
            }
        }
    }

    /// A sweep of an operating point: each signal against the value swept.
    fn swept_points(&self, ran: &Ran, chosen: &[(String, String, Hsla)]) -> Vec<Plot> {
        let x = Arc::new(ran.found.swept.clone());
        let mut plots = vec![];
        for (unit, of_current) in [("V", false), ("A", true)] {
            let mine = chosen
                .iter()
                .filter(|(name, ..)| is_current(ran.results(), name) == of_current);
            let traces: Vec<Trace> = mine
                .map(|(name, signal, colour)| Trace {
                    name: signal.clone(),
                    colour: *colour,
                    x: x.clone(),
                    values: ran
                        .found
                        .runs
                        .iter()
                        .map(|r| r.vector(name).map_or(f64::NAN, |v| v.values[0]))
                        .collect(),
                    wide: 1.6,
                    read: true,
                    legend: Some(signal.clone()),
                })
                .collect();
            if !traces.is_empty() {
                plots.push(self.plot(ran, unit, ran.found.swept_unit, traces));
            }
        }
        plots
    }

    fn plot(&self, ran: &Ran, y_unit: &'static str, x_unit: &'static str, traces: Vec<Trace>) -> Plot {
        let log = match (ran.way, ran.results().scale.values.len() < 2) {
            (Way::Sweep, true) => ran.logarithmic,
            _ => matches!(ran.analysis.scale(), Some(Scale::Decade | Scale::Octave)),
        };
        Plot {
            log,
            x_unit,
            y_unit,
            traces,
            cursor: self.circuit.cursor,
            note: steps_note(ran),
        }
    }
}

/// Which step of a sweep is which, as only the last is named: "R1 = 500 Ω faint to 2.00 kΩ strong".
/// For Monte Carlo and worst case, what the two lines of each signal are.
fn steps_note(ran: &Ran) -> Option<String> {
    let is_point = ran.results().scale.values.len() < 2;
    match ran.way {
        _ if is_point => return None,
        Way::Once => return None,
        Way::MonteCarlo | Way::WorstCase => {
            let count = ran.found.runs.len();
            return Some(format!("Lowest and highest of {count} runs"));
        }
        Way::Sweep => {}
    }
    let (first, last) = (ran.found.labels.first()?, ran.found.labels.last()?);
    let last = last.split_once(" = ").map_or(last.as_str(), |(_, value)| value);
    Some(format!("{first} faint to {last} strong"))
}

fn value(vector: &Vector, at: usize) -> f64 {
    vector.values[at]
}

fn series(vector: &Vector, quantity: Quantity, phase: bool) -> Vec<f64> {
    let mut values: Vec<f64> = (0..vector.values.len()).map(|at| quantity(vector, at)).collect();
    if phase {
        unwrap(&mut values);
    }
    values
}

fn is_current(results: &Results, name: &str) -> bool {
    results.vector(name).is_some_and(|v| v.unit.starts_with("current"))
}

fn x_unit(analysis: &Analysis) -> &'static str {
    match analysis {
        Analysis::Ac { .. } | Analysis::Noise { .. } => "Hz",
        Analysis::DcSweep { source, .. } if source.starts_with(['I', 'i']) => "A",
        Analysis::DcSweep { .. } => "V",
        _ => "s",
    }
}
