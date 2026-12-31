//! One analysis run many times, with values of parts changed between runs: a sweep of one part,
//! a tuned value, and Monte Carlo or worst case over the parts' tolerances.
//!
//! As KiCad's tuners do (eeschema/sim/simulator_frame_ui.cpp, applyTuners), values are changed
//! with ngspice's `alter`, here in a control script that runs every step in one ngspice, so that
//! a thousand runs cost one start of it.
//!
//! - `tunable`: which parts can be changed, and the command that changes one.
//! - `sweep`: the values of a sweep, from a list or a linear or logarithmic range.
//! - `tolerance`: a part's tolerance, from its Tolerance field or its Value.
//! - `draws`: the values of Monte Carlo runs and of the corners of worst case.
//! - `statistics`: the mean, spread and histogram of a measurement, and the envelope of traces.
//! - `plan`: a whole simulation as asked for, which makes the runs of all these.

mod draws;
mod plan;
mod statistics;
mod sweep;
mod tolerance;
mod tunable;

use std::path::Path;
use std::sync::atomic::AtomicBool;

pub use draws::{Distribution, MOST_CORNERS, Varied, corners, draws};
pub use plan::{Found, MOST_MONTE_CARLO, Mode, Plan, RUNS, label, monte_carlo_runs};
pub use statistics::{Histogram, Spread, envelope, histogram, spread, value_at};
pub use sweep::{Spacing, Sweep};
pub use tolerance::tolerance;
pub(crate) use tolerance::written;
pub use tunable::Tunable;

use crate::run::{Results, failure, ngspice_in, raw};

/// The most runs one control script is given.
pub const MOST_RUNS: usize = 10_000;

/// Runs the netlist, which holds one analysis, once for each list of changes, each a command of
/// [`Tunable::alter`]. `done` is told how many runs are finished. Setting `stop` ends ngspice and
/// gives [`crate::STOPPED`].
pub fn run_each(
    netlist: &str,
    runs: &[Vec<String>],
    noise: bool,
    folder: &Path,
    stop: &AtomicBool,
    done: &(dyn Fn(usize) + Sync),
) -> Result<Vec<Results>, String> {
    if runs.is_empty() || runs.len() > MOST_RUNS {
        return Err(format!("Between 1 and {MOST_RUNS} runs can be made at once."));
    }
    let body = netlist.strip_suffix(".end\n").unwrap_or(netlist);
    let text = format!("{body}{}.end\n", control(runs, noise));
    let file = |run: usize| folder.join(format!("run{run}.raw"));
    for run in 0..runs.len() {
        let _ = std::fs::remove_file(file(run));
    }
    let mut finished = 0;
    let mut waiting = || {
        while finished < runs.len() && file(finished).exists() {
            finished += 1;
            done(finished);
        }
    };
    let said = ngspice_in(folder, &text, &["-b", "circuit.cir"], stop, &mut waiting)?;
    let mut all = Vec::with_capacity(runs.len());
    for run in 0..runs.len() {
        let bytes = std::fs::read(file(run)).map_err(|_| match runs.len() {
            1 => failure(&said),
            _ => format!("Run {} of {}: {}", run + 1, runs.len(), failure(&said)),
        })?;
        let totals = match noise {
            true => std::fs::read(folder.join(format!("total{run}.raw"))).unwrap_or_default(),
            false => vec![],
        };
        all.push(raw::read(&[bytes, totals].concat())?);
    }
    done(runs.len());
    Ok(all)
}

/// The control script: for each run its changes, the analysis, and its results written to a file
/// of their own, after which they are let go so that memory doesn't grow with the runs.
fn control(runs: &[Vec<String>], noise: bool) -> String {
    let mut out = String::from(".control\nset filetype=binary\n");
    for (at, changes) in runs.iter().enumerate() {
        for change in changes {
            out += change;
            out.push('\n');
        }
        out += "run\n";
        // Noise leaves its integrated plot current, after the plot of its densities.
        if noise {
            out += &format!("write total{at}.raw all\nsetplot previous\n");
        }
        out += &format!("write run{at}.raw all\ndestroy all\n");
    }
    out + "quit\n.endc\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_run_has_its_changes_and_its_own_file() {
        let runs = vec![vec!["alter @R1=1000".to_owned()], vec!["alter @R1=2000".to_owned()]];
        let script = control(&runs, false);
        assert_eq!(
            script,
            ".control\nset filetype=binary\nalter @R1=1000\nrun\nwrite run0.raw all\ndestroy all\n\
             alter @R1=2000\nrun\nwrite run1.raw all\ndestroy all\nquit\n.endc\n"
        );
        assert!(control(&runs[..1], true).contains("run\nwrite total0.raw all\nsetplot previous\nwrite run0.raw"));
    }

    #[test]
    fn too_many_runs_or_none_are_refused() {
        let folder = std::env::temp_dir();
        let stop = AtomicBool::new(false);
        assert!(run_each(".end\n", &[], false, &folder, &stop, &|_| ()).is_err());
        let many = vec![vec![]; MOST_RUNS + 1];
        assert!(run_each(".end\n", &many, false, &folder, &stop, &|_| ()).is_err());
    }
}
