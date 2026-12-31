//! The ways of running and the tuned parts, kept in the project's own file, as KiCad's workbook
//! has no place for them: KiCad doesn't keep its tuners. Written when they change or a run starts.

use ecad_spice::runs::{Distribution, Spacing};
use gpui::Context;
use serde_json::{Map, Value, json};

use super::{Way, Ways, tuning::Tuner};
use crate::{design::project_file, workspace::Workspace};

const KEY: &str = "circuit";

impl Workspace {
    /// Reads them for the project opened. A file that can't be read leaves them as they start.
    pub(super) fn read_circuit_ways(&mut self) {
        let Some(top) = &self.design.demands.top_sheet else {
            return;
        };
        if let Ok(Some(part)) = project_file::part(&project_file::beside(top), KEY) {
            self.circuit.ways = read(&part);
        }
    }

    /// Writes them, keeping the rest of the file.
    pub(super) fn keep_circuit_ways(&mut self, cx: &mut Context<Self>) {
        let Some(top) = &self.design.demands.top_sheet else {
            return;
        };
        let ways = self.circuit.ways.clone();
        let kept = project_file::change_part(&project_file::beside(top), KEY, |part| {
            part.clear();
            if ways != Ways::default() {
                part.extend(write(&ways));
            }
        });
        if let Err(why) = kept {
            self.flash(why, cx);
        }
    }
}

const NAMES: [(Way, &str); 4] = [
    (Way::Once, "once"),
    (Way::Sweep, "sweep"),
    (Way::MonteCarlo, "monte_carlo"),
    (Way::WorstCase, "worst_case"),
];
const SPACINGS: [(Spacing, &str); 3] = [
    (Spacing::List, "list"),
    (Spacing::Linear, "linear"),
    (Spacing::Logarithmic, "logarithmic"),
];
const SPREADS: [(Distribution, &str); 2] = [(Distribution::Uniform, "uniform"), (Distribution::Gaussian, "gaussian")];

fn write(ways: &Ways) -> Map<String, Value> {
    let tuners: Vec<Value> = ways
        .tuners
        .iter()
        .map(|t| json!({"part": t.reference, "value": t.value, "from": t.range[0], "to": t.range[1], "unit": t.unit}))
        .collect();
    let all = json!({
        "way": name(&NAMES, ways.chosen),
        "sweep": {
            "part": ways.sweep.part, "spacing": name(&SPACINGS, ways.sweep.spacing), "list": ways.sweep.list,
            "from": ways.sweep.from, "to": ways.sweep.to, "steps": ways.sweep.steps,
        },
        "monte_carlo": {"runs": ways.runs, "spread": name(&SPREADS, ways.distribution), "seed": ways.seed},
        "tuners": tuners,
    });
    all.as_object().cloned().unwrap_or_default()
}

/// What can be read of them; anything else stays as it starts.
fn read(part: &Map<String, Value>) -> Ways {
    let mut ways = Ways::default();
    let all = Value::Object(part.clone());
    let text = |at: &str| all.pointer(at);
    let words = |at: &str| text(at).and_then(Value::as_str).map(str::to_owned);
    if let Some(way) = pick(&NAMES, words("/way")) {
        ways.chosen = way;
    }
    let sweep = &mut ways.sweep;
    for (slot, at) in [
        (&mut sweep.part, "/sweep/part"),
        (&mut sweep.list, "/sweep/list"),
        (&mut sweep.from, "/sweep/from"),
        (&mut sweep.to, "/sweep/to"),
        (&mut sweep.steps, "/sweep/steps"),
    ] {
        if let Some(found) = words(at) {
            *slot = found;
        }
    }
    if let Some(spacing) = pick(&SPACINGS, words("/sweep/spacing")) {
        sweep.spacing = spacing;
    }
    if let Some(runs) = words("/monte_carlo/runs") {
        ways.runs = runs;
    }
    if let Some(spread) = pick(&SPREADS, words("/monte_carlo/spread")) {
        ways.distribution = spread;
    }
    if let Some(seed) = text("/monte_carlo/seed").and_then(Value::as_u64) {
        ways.seed = seed;
    }
    let tuners = part.get("tuners").and_then(Value::as_array).into_iter().flatten();
    ways.tuners = tuners.filter_map(tuner).collect();
    ways
}

fn name<T: PartialEq>(all: &[(T, &'static str)], value: T) -> &'static str {
    all.iter().find(|(t, _)| *t == value).map_or(all[0].1, |(_, name)| name)
}

fn pick<T: Copy>(all: &[(T, &str)], word: Option<String>) -> Option<T> {
    all.iter()
        .find(|(_, name)| Some(*name) == word.as_deref())
        .map(|(t, _)| *t)
}

fn tuner(value: &Value) -> Option<Tuner> {
    let number = |at: &str| value.get(at).and_then(Value::as_f64).filter(|v| v.is_finite());
    let unit = match value.get("unit").and_then(Value::as_str)? {
        "Ω" => "Ω",
        "F" => "F",
        "H" => "H",
        "V" => "V",
        "A" => "A",
        _ => "",
    };
    let range = [number("from")?, number("to")?];
    (range[0] < range[1]).then_some(())?;
    Some(Tuner {
        reference: value.get("part")?.as_str()?.to_owned(),
        value: number("value")?.clamp(range[0], range[1]),
        range,
        unit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_are_kept_and_read_back() {
        let mut ways = Ways {
            chosen: Way::MonteCarlo,
            runs: "500".into(),
            distribution: Distribution::Gaussian,
            seed: 42,
            ..Ways::default()
        };
        ways.sweep.part = "R2".into();
        ways.sweep.spacing = Spacing::Logarithmic;
        ways.tuners.push(Tuner {
            reference: "C1".into(),
            value: 2e-9,
            range: [0.5e-9, 2e-9],
            unit: "F",
        });
        assert_eq!(read(&write(&ways)), ways);
    }

    #[test]
    fn what_cant_be_read_stays_as_it_starts() {
        let damaged = json!({"way": "sideways", "monte_carlo": {"seed": -3}, "tuners": [{"part": "R1", "value": 1, "from": 5, "to": 2, "unit": "Ω"}]});
        assert_eq!(read(damaged.as_object().unwrap()), Ways::default());
    }
}
