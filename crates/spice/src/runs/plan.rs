//! A simulation as it is asked for, in the window or by the assistant: the analysis, how often it
//! runs and with which parts changed, and the values tuned by hand. [`Plan::run`] makes the runs
//! and gives what each found, with what was changed in it.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::{Distribution, Sweep, Tunable, Varied, corners, draws, run_each};
use crate::{Analysis, Netlist, Results, engineering, run::run};

/// How an analysis is run.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Once,
    /// Once for each value of one part.
    Sweep(Sweep),
    /// Many times with every part that has a tolerance drawn at random inside it.
    MonteCarlo {
        runs: String,
        distribution: Distribution,
        seed: u64,
    },
    /// Once at every corner of the parts' tolerances.
    WorstCase,
}

/// One simulation as asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub analysis: Analysis,
    pub mode: Mode,
    /// Parts set by hand to other values than their own, by reference.
    pub tuned: Vec<(String, f64)>,
}

/// What every run of a plan found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub runs: Vec<Results>,
    /// What each run changed, such as `R1 = 2.20 kΩ`. Empty for a single run.
    pub labels: Vec<String>,
    /// A sweep's values, one for each run, with their unit.
    pub swept: Vec<f64>,
    pub swept_unit: &'static str,
    /// The parts a Monte Carlo or worst case varied, with their tolerances.
    pub varied: Vec<Varied>,
}

/// Runs Monte Carlo takes unless told otherwise, and the most.
pub const RUNS: &str = "100";
pub const MOST_MONTE_CARLO: usize = 2000;

impl Plan {
    /// What is wrong with it before anything runs, such as a part that can't be tuned.
    pub fn check(&self, netlist: &Netlist) -> Result<(), String> {
        self.analysis.command()?;
        self.changes(netlist).map(|_| ())
    }

    /// How many runs it makes, or why it can't.
    pub fn count(&self, netlist: &Netlist) -> Result<usize, String> {
        Ok(self.changes(netlist)?.0.len())
    }

    /// Runs it on the netlist, in `folder`. `done` is told how many runs are finished.
    pub fn run(
        &self,
        netlist: &Netlist,
        folder: &Path,
        stop: &AtomicBool,
        done: &(dyn Fn(usize) + Sync),
    ) -> Result<Found, String> {
        let command = self.analysis.command()?;
        let text = netlist.text(Some(&command));
        let (runs, mut found) = self.changes(netlist)?;
        let noise = matches!(self.analysis, Analysis::Noise { .. });
        // One run with nothing changed is run as KiCad runs it, so the answers are KiCad's to the bit.
        found.runs = match runs.as_slice() {
            [none] if none.is_empty() => vec![run(&text, folder, stop)?],
            _ => run_each(&text, &runs, noise, folder, stop, done)?,
        };
        Ok(found)
    }

    /// The commands of each run, and what is known of the runs before they are made.
    fn changes(&self, netlist: &Netlist) -> Result<(Vec<Vec<String>>, Found), String> {
        let mut tuned = vec![];
        for (reference, value) in &self.tuned {
            let part = Tunable::find(netlist, reference)?;
            part.check(*value)?;
            tuned.push((part, *value));
        }
        let base: Vec<String> = tuned.iter().map(|(part, value)| part.alter(*value)).collect();
        let mut found = Found::default();
        let with = |extra: Vec<String>| base.iter().cloned().chain(extra).collect::<Vec<_>>();
        let runs = match &self.mode {
            Mode::Once => vec![base.clone()],
            Mode::Sweep(sweep) => {
                let values = sweep.values()?;
                let part = Tunable::find(netlist, &sweep.part)?;
                values.iter().try_for_each(|v| part.check(*v))?;
                found.labels = values.iter().map(|v| label(&part, *v)).collect();
                (found.swept, found.swept_unit) = (values.clone(), part.unit);
                values.iter().map(|v| with(vec![part.alter(*v)])).collect()
            }
            Mode::MonteCarlo {
                runs,
                distribution,
                seed,
            } => {
                let count = monte_carlo_runs(runs)?;
                found.varied = varied(netlist, &tuned)?;
                let draws = draws(&found.varied, count, *distribution, *seed);
                found.labels = (1..=count).map(|n| format!("Run {n}")).collect();
                draws.iter().map(|values| with(alters(&found.varied, values))).collect()
            }
            Mode::WorstCase => {
                found.varied = varied(netlist, &tuned)?;
                let corners = corners(&found.varied)?;
                found.labels = corners
                    .iter()
                    .map(|values| corner_label(&found.varied, values))
                    .collect();
                corners
                    .iter()
                    .map(|values| with(alters(&found.varied, values)))
                    .collect()
            }
        };
        Ok((runs, found))
    }
}

/// How many Monte Carlo runs were asked for, or why that can't be.
pub fn monte_carlo_runs(typed: &str) -> Result<usize, String> {
    match typed.trim().parse::<usize>() {
        Ok(count) if (2..=MOST_MONTE_CARLO).contains(&count) => Ok(count),
        _ => Err(format!("Runs must be a whole number from 2 to {MOST_MONTE_CARLO}.")),
    }
}

/// The parts with tolerances, each around its tuned value if it has one.
fn varied(netlist: &Netlist, tuned: &[(Tunable, f64)]) -> Result<Vec<Varied>, String> {
    let mut all = Varied::all(netlist);
    if all.is_empty() {
        return Err("No part has a tolerance. Give parts a Tolerance field, such as ±1%.".into());
    }
    for varied in &mut all {
        if let Some((_, value)) = tuned.iter().find(|(part, _)| part.reference == varied.part.reference) {
            varied.tolerance *= value / varied.part.value;
            varied.part.value = *value;
        }
    }
    Ok(all)
}

fn alters(varied: &[Varied], values: &[f64]) -> Vec<String> {
    varied
        .iter()
        .zip(values)
        .map(|(v, value)| v.part.alter(*value))
        .collect()
}

/// Such as `R1 = 2.20 kΩ`.
pub fn label(part: &Tunable, value: f64) -> String {
    match part.unit {
        "" => format!("{} = {value:.3}", part.reference),
        unit => format!("{} = {}", part.reference, engineering(value, unit)),
    }
}

/// Such as `R1 +, R2 −`.
fn corner_label(varied: &[Varied], values: &[f64]) -> String {
    let ends = varied.iter().zip(values).map(|(v, value)| {
        let sign = if *value > v.part.value { "+" } else { "−" };
        format!("{} {sign}", v.part.reference)
    });
    ends.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_of_monte_carlo_are_checked() {
        assert_eq!(monte_carlo_runs(" 100 "), Ok(100));
        assert!(monte_carlo_runs("1").is_err());
        assert!(monte_carlo_runs("2001").is_err());
        assert!(monte_carlo_runs("ten").is_err());
    }

    #[test]
    fn labels_say_what_each_run_changed() {
        let part = Tunable::for_test("R1", 1000.0);
        assert_eq!(label(&part, 2200.0), "R1 = 2.20 kΩ");
        let varied = [
            Varied {
                part: part.clone(),
                tolerance: 10.0,
            },
            Varied {
                part: Tunable::for_test("R2", 1000.0),
                tolerance: 10.0,
            },
        ];
        assert_eq!(corner_label(&varied, &[1010.0, 990.0]), "R1 +, R2 −");
    }
}
