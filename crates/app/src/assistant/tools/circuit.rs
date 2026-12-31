//! `simulate` of the circuit: ngspice on the schematic, with the same analyses, ways of running and
//! tuned values as the Circuit part of the Simulation panel. What it answers are the signals'
//! values at a few points, or their spread over Monte Carlo and worst case runs. Its list of tools
//! says little of the settings, so what is refused says what is taken.

use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_spice::{
    Analysis, Netlist, Project, Results, Scale, Setting, engineering,
    runs::{Distribution, Found, Mode, Plan, RUNS, Spacing, Sweep, spread, value_at},
};
use serde_json::Value;

use super::{Answer, Known};
use crate::checks::schematic::simulation_project;

const ANALYSES: [&str; 5] = ["op", "dc", "ac", "tran", "noise"];

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let plan = plan(given)?;
    let design = &known.design;
    let project = simulation_project(design).unwrap_or_else(|| Project {
        folder: std::env::temp_dir(),
        shared_symbols: None,
    });
    let netlist = Netlist::read(&design.schematic, &design.nets, &project);
    let stopping: Vec<&str> = netlist.problems.iter().filter(|p| p.stops).map(|p| &*p.text).collect();
    if !stopping.is_empty() {
        return Err(stopping.join(" "));
    }
    static RUNS_MADE: AtomicUsize = AtomicUsize::new(0);
    let number = RUNS_MADE.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("kestrel-asked-circuit-{}-{number}", std::process::id()));
    let found = plan.run(&netlist, &folder, &known.stop, &|_| ());
    let _ = std::fs::remove_dir_all(&folder);
    let found = found?;
    let signals = signals(given, &netlist, &found.runs[0])?;
    let at = points(given, &plan.analysis, &found.runs[0]);
    let about = |signal: &str| {
        let into = netlist.pin_of(signal);
        into.map_or(signal.to_owned(), |(part, pin)| {
            format!("{signal}, positive into pin {pin} of {part}")
        })
    };
    let signals: Vec<_> = signals
        .into_iter()
        .map(|(name, signal)| (name, about(&signal)))
        .collect();
    Ok(Answer::new(said(&plan, &found, &signals, &at)))
}

/// The plan the agent asked for, checked as the panel checks it.
fn plan(given: &Value) -> Result<Plan, String> {
    let kind = given["analysis"].as_str().unwrap_or_default();
    let index = ANALYSES.iter().position(|a| *a == kind);
    let index = index.ok_or("figures need analysis: op, dc, ac, tran or noise, and its settings by name.")?;
    let mut analysis = Analysis::new(index);
    // Everything but these is a setting of the analysis.
    let settings = given.as_object().into_iter().flatten();
    let settings = settings.filter(|(name, _)| !["analysis", "run", "tuned", "signals", "at"].contains(&name.as_str()));
    for (name, value) in settings {
        let typed = match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        if name == "scale" {
            let scale = Scale::read(&typed).ok_or("scale is dec, oct or lin.")?;
            analysis.set_scale(scale);
            continue;
        }
        let named = setting(name).filter(|s| analysis.settings().iter().any(|(has, _)| has == s));
        let setting = named.ok_or_else(|| no_setting(&analysis, kind, name))?;
        analysis.set(setting, &typed)?;
    }
    analysis.command()?;
    let mode = mode(given)?;
    let tuned = given["tuned"].as_object().into_iter().flatten();
    let tuned = tuned.map(|(part, value)| match value.as_f64() {
        Some(value) => Ok((part.clone(), value)),
        None => Err(format!("tuned {part} needs a number.")),
    });
    Ok(Plan {
        analysis,
        mode,
        tuned: tuned.collect::<Result<_, String>>()?,
    })
}

/// What to tell the agent of a setting the analysis doesn't have: those it has.
fn no_setting(analysis: &Analysis, kind: &str, name: &str) -> String {
    let has: Vec<&str> = analysis
        .settings()
        .iter()
        .filter_map(|(s, _)| SETTINGS.iter().find(|n| n.1 == *s))
        .map(|n| n.0)
        .collect();
    let scale = if analysis.scale().is_some() {
        ", scale (dec, oct or lin)"
    } else {
        ""
    };
    match has.is_empty() {
        true => format!("{kind} has no settings."),
        false => format!("{kind} has no setting {name}. It has {}{scale}.", has.join(", ")),
    }
}

const SETTINGS: [(&str, Setting); 7] = [
    ("source", Setting::Source),
    ("start", Setting::Start),
    ("stop", Setting::Stop),
    ("step", Setting::Step),
    ("points", Setting::Points),
    ("output", Setting::Output),
    ("reference", Setting::Reference),
];

fn setting(name: &str) -> Option<Setting> {
    SETTINGS.iter().find(|n| n.0 == name).map(|n| n.1)
}

fn mode(given: &Value) -> Result<Mode, String> {
    let text = |value: &Value| match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let run = &given["run"];
    Ok(match run["how"].as_str().unwrap_or("once") {
        "once" => Mode::Once,
        "sweep" if run["part"].is_null() => {
            return Err("A sweep takes part, and values, or from, to, steps and spacing (linear or log).".into());
        }
        "sweep" => {
            let sweep = run;
            let listed = sweep["values"]
                .as_array()
                .map(|all| all.iter().map(text).collect::<Vec<_>>().join(" "));
            let spacing = match (&listed, sweep["spacing"].as_str()) {
                (Some(_), _) => Spacing::List,
                (None, Some("log")) => Spacing::Logarithmic,
                _ => Spacing::Linear,
            };
            Mode::Sweep(Sweep {
                part: text(&sweep["part"]),
                spacing,
                list: listed.unwrap_or_default(),
                from: text(&sweep["from"]),
                to: text(&sweep["to"]),
                steps: match &sweep["steps"] {
                    Value::Null => "5".into(),
                    steps => text(steps),
                },
            })
        }
        "monte_carlo" => {
            let asked = run;
            Mode::MonteCarlo {
                runs: match &asked["runs"] {
                    Value::Null => RUNS.into(),
                    runs => text(runs),
                },
                distribution: match asked["spread"].as_str() {
                    Some("gaussian") => Distribution::Gaussian,
                    _ => Distribution::Uniform,
                },
                seed: asked["seed"].as_u64().unwrap_or(1),
            }
        }
        "worst_case" => Mode::WorstCase,
        other => {
            return Err(format!(
                "run how {other} is none of once, sweep, monte_carlo {{runs, spread: uniform or gaussian, seed}} or worst_case."
            ));
        }
    })
}

/// The vectors asked about, by ngspice's name with KiCad's beside it: those given, or the first
/// few labelled nets. A net's name asks for its voltage and a pin such as `Q1.1` for its current, as a click of the
/// probe does.
fn signals(given: &Value, netlist: &Netlist, first: &Results) -> Result<Vec<(String, String)>, String> {
    let all: Vec<(String, String)> = first
        .vectors
        .iter()
        .map(|v| (v.name.clone(), netlist.signal(&v.name)))
        .collect();
    let asked = super::given::names(given, "signals");
    if asked.is_empty() {
        let noise = all.iter().filter(|(n, _)| n.ends_with("noise_spectrum"));
        let labelled = all
            .iter()
            .filter(|(n, s)| s.starts_with("V(/") && netlist.is_on_schematic(n));
        return Ok(noise.chain(labelled).take(6).cloned().collect());
    }
    let called = |name: &str| {
        let is_it = |(n, s): &&(String, String)| s.eq_ignore_ascii_case(name) || n.eq_ignore_ascii_case(name);
        all.iter().find(is_it).cloned()
    };
    let find = |name: &String| {
        if let Some(found) = called(name) {
            return Ok(found);
        }
        let pin = name.rsplit_once('.');
        let pin = pin.filter(|(part, _)| netlist.elements.iter().any(|e| e.reference == *part));
        let signal = match pin {
            Some((part, pin)) => Ok(netlist.current_into(part, pin)?.signal),
            None => netlist.voltage_of(name),
        };
        signal.as_deref().ok().and_then(called).ok_or_else(|| {
            let why = signal.as_ref().err().map_or(String::new(), |why| format!(" {why}"));
            let some: Vec<&str> = all.iter().take(12).map(|(_, s)| s.as_str()).collect();
            format!(
                "There is no signal {name}.{why} Some there are: {}. A pin such as R1.1 gives its current.",
                some.join(", ")
            )
        })
    };
    asked.iter().map(find).collect()
}

/// Where along the scale to read: as asked, or five points across it.
fn points(given: &Value, analysis: &Analysis, first: &Results) -> Vec<f64> {
    let asked: Vec<f64> = given["at"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect();
    let scale = &first.scale.values;
    let (Some(low), Some(high)) = (scale.first(), scale.last()) else {
        return vec![];
    };
    if !asked.is_empty() {
        return asked;
    }
    let log = matches!(analysis.scale(), Some(Scale::Decade | Scale::Octave)) && *low > 0.0;
    let across = |share: f64| match log {
        true => 10f64.powf(low.log10() + share * (high.log10() - low.log10())),
        false => low + share * (high - low),
    };
    [0.0, 0.25, 0.5, 0.75, 1.0].map(across).to_vec()
}

fn said(plan: &Plan, found: &Found, signals: &[(String, String)], at: &[f64]) -> String {
    let first = &found.runs[0];
    let x_unit = match plan.analysis {
        Analysis::Ac { .. } | Analysis::Noise { .. } => "Hz",
        Analysis::Transient { .. } => "s",
        _ => "",
    };
    let mut out = format!(
        "{}: {} runs.\n",
        plan.analysis.command().unwrap_or_default(),
        found.runs.len()
    );
    for varied in &found.varied {
        out += &format!(
            "Varied {} by ±{}.\n",
            varied.part.reference,
            engineering(varied.tolerance, varied.part.unit)
        );
    }
    let is_spread = matches!(plan.mode, Mode::MonteCarlo { .. } | Mode::WorstCase);
    let read = |run: &Results, name: &str, x: Option<f64>| reading(run, name, x, &plan.analysis);
    let places: Vec<Option<f64>> = match at.is_empty() {
        true => vec![None],
        false => at.iter().map(|x| Some(*x)).collect(),
    };
    for (name, signal) in signals {
        out += &format!("{signal}:\n");
        for x in &places {
            let place = x.map_or(String::new(), |x| format!("at {}: ", engineering(x, x_unit)));
            if is_spread {
                let values: Vec<f64> = found.runs.iter().map(|run| read(run, name, *x).0).collect();
                if let Some(s) = spread(&values) {
                    let unit = read(first, name, *x).2;
                    out += &format!(
                        "- {place}mean {}, σ {}, {} to {}\n",
                        engineering(s.mean, unit),
                        engineering(s.deviation, unit),
                        engineering(s.lowest, unit),
                        engineering(s.highest, unit)
                    );
                }
                continue;
            }
            for (run, label) in found.runs.iter().zip(labels(found)) {
                let (value, phase, unit) = read(run, name, *x);
                let phase = phase.map_or(String::new(), |p| format!(", {p:.1}°"));
                out += &format!("- {label}{place}{}{phase}\n", engineering(value, unit));
            }
        }
    }
    for (at, total) in first.totals.iter().enumerate() {
        let each = found
            .runs
            .iter()
            .filter_map(|r| r.totals.get(at)?.values.first().copied());
        let each: Vec<String> = each.map(|v| engineering(v, "V")).collect();
        out += &format!("{} over the band: {}\n", total.name, each.join(", "));
    }
    out
}

fn labels(found: &Found) -> Vec<String> {
    match found.labels.is_empty() {
        true => vec![String::new()],
        false => found.labels.iter().map(|l| format!("{l}, ")).collect(),
    }
}

/// A signal's value at `x`, in dB with its phase for AC, and its unit.
fn reading(run: &Results, name: &str, x: Option<f64>, analysis: &Analysis) -> (f64, Option<f64>, &'static str) {
    let Some(vector) = run.vector(name) else {
        return (f64::NAN, None, "");
    };
    let at = |values: &[f64]| match x {
        Some(x) => value_at(&run.scale.values, values, x),
        None => values.first().copied().unwrap_or(f64::NAN),
    };
    let count = vector.values.len();
    match analysis {
        Analysis::Ac { .. } => {
            let gain: Vec<f64> = (0..count).map(|i| vector.decibels(i)).collect();
            let phase: Vec<f64> = (0..count).map(|i| vector.phase(i)).collect();
            (at(&gain), Some(at(&phase)), "dB")
        }
        Analysis::Noise { .. } => (at(&vector.values), None, "V/√Hz"),
        _ if vector.unit.starts_with("current") => (at(&vector.values), None, "A"),
        _ => (at(&vector.values), None, "V"),
    }
}
