//! Circuit simulation, in the Simulation panel beside the schematic: one of five analyses set up,
//! run by ngspice away from the window, its signals plotted with a cursor that reads them, and the
//! voltages of an operating point written beside the nets on the sheets. What `crates/spice`
//! works out is only shown here.
//!
//! - `setup`: the analyses and the boxes of their settings, kept in KiCad's simulator workbook
//! - `ways`: running once, as a sweep, Monte Carlo or worst case, and their settings; `tuning`: values
//!   changed by a slider, which run again as they move; `kept`: both, kept in the project's own file
//! - `running`: running the analysis, and taking in what it found
//! - `panel`: the panel: the choice of analysis, its settings, the signals and their figures
//! - `signals`: which signals are plotted, and what of the sheets has their colours; `probe`: choosing them by a
//!   click on the schematic
//! - `plot`: the chart of the signals, against time, frequency or a swept source; `traces`: the traces of
//!   many runs; `axes`: the figures along its sides; `spread`: the histogram of a measurement over many runs

mod axes;
mod kept;
mod panel;
mod plot;
mod probe;
mod running;
mod setup;
mod signals;
mod spread;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_probe;
#[cfg(test)]
mod tests_ways;
mod traces;
mod tuning;
mod ways;

pub(crate) use plot::{Plot, Trace};

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use ecad_spice::{Analysis, Netlist, Results, Setting, runs::Found};
use gpui::{Context, Task};

pub(crate) use ways::{Way, Ways};

use crate::{
    editing::typed::TypedBoxes,
    workspace::{View, Workspace},
};

/// What the panel has of circuit simulation.
pub(crate) struct Circuit {
    /// The circuit is shown in the Simulation panel, and not the board.
    pub shown: bool,
    /// Each of the five with its settings, in the order of [`Analysis::NAMES`].
    pub analyses: [Analysis; 5],
    pub chosen: usize,
    boxes: TypedBoxes<(usize, Setting), usize>,
    /// How it is run, and the parts tuned.
    pub ways: Ways,
    way_boxes: TypedBoxes<ways::Entry, ()>,
    /// The tuned value changed, and runs again in a moment unless it changes again first.
    tuning: Option<Task<()>>,
    /// The workbook the settings were read from, and are written to.
    workbook: Option<PathBuf>,
    /// Why the workbook couldn't be read. It isn't written over then.
    unread: Option<String>,
    running: Option<Running>,
    pub ran: Option<Arc<Ran>>,
    /// Why the last run gave nothing, in words for the user.
    pub failed: Option<String>,
    /// The signals plotted, by KiCad's names such as `V(/out)`, for each analysis.
    pub plotted: [Vec<String>; 5],
    probe: probe::Probe,
    /// Where the cursor is, from 0 at the left of the plot to 1.
    pub cursor: Option<f64>,
}

/// A run going on. Dropping it, by a new run, Stop or another project, ends ngspice.
struct Running {
    _task: Task<()>,
    _ticker: Task<()>,
    stop: Arc<AtomicBool>,
    /// How many of its runs are done, and how many there are once that is known.
    done: Arc<AtomicUsize>,
    count: Arc<AtomicUsize>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Which opening of a project, and which state of its schematic then. A step that is undone gives the same one again.
type State = (u32, u64);

/// What one run, or the runs of a sweep, Monte Carlo or worst case, found.
pub(crate) struct Ran {
    pub analysis: Analysis,
    /// How it was run.
    pub way: Way,
    /// A sweep that steps by ratio, whose operating points are plotted on a log scale.
    pub logarithmic: bool,
    pub found: Found,
    /// KiCad's name of each vector of the first run, in their order.
    pub signals: Vec<String>,
    /// The signals of nets and parts of the schematic, without those inside a model.
    pub listed: Vec<String>,
    /// The state of the schematic it was run on, and its netlist.
    state: State,
    netlist: Arc<Netlist>,
    /// The voltage of each net by its name on the schematic, after an operating point.
    pub voltages: BTreeMap<Arc<str>, f64>,
    /// What was wrong with parts that still let it run.
    pub problems: Vec<String>,
}

impl Default for Circuit {
    fn default() -> Self {
        Self {
            shown: false,
            analyses: [0, 1, 2, 3, 4].map(Analysis::new),
            chosen: 3,
            boxes: TypedBoxes::default(),
            ways: Ways::default(),
            way_boxes: TypedBoxes::default(),
            tuning: None,
            workbook: None,
            unread: None,
            running: None,
            ran: None,
            failed: None,
            plotted: Default::default(),
            probe: probe::Probe::default(),
            cursor: None,
        }
    }
}

impl Workspace {
    /// Whether the Simulation panel shows the circuit: when it is chosen, or when there is no board.
    pub(crate) fn circuit_shown(&self) -> bool {
        self.circuit.shown || !self.design.has_board
    }

    /// Shows the circuit or the board in the Simulation panel. The circuit is simulated on the schematic, so that
    /// comes to the front.
    pub(crate) fn show_circuit(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.circuit.shown = shown;
        if shown && matches!(self.view, View::Board | View::Simulate) {
            self.set_view(View::Schematic, cx);
        }
        if !shown && self.probes() {
            self.put_tool_away(cx);
        }
        self.follow_sheet_style(cx);
        cx.notify();
    }
}

impl Circuit {
    pub(crate) fn analysis(&self) -> &Analysis {
        &self.analyses[self.chosen]
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// How many runs are done of how many, while more than one runs.
    pub(crate) fn progress(&self) -> Option<(usize, usize)> {
        let running = self.running.as_ref()?;
        let count = running.count.load(Ordering::Relaxed);
        (count > 1).then(|| (running.done.load(Ordering::Relaxed), count))
    }
}

impl Ran {
    /// What the first run found, which is the only one of a run made once.
    pub(crate) fn results(&self) -> &Results {
        &self.found.runs[0]
    }

    /// One operating point, which has values and no plot.
    fn is_one_point(&self) -> bool {
        self.way == Way::Once && self.analysis.index() == 0
    }
}
