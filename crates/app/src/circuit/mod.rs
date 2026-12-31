//! Circuit simulation, in the Simulation panel beside the schematic: one of five analyses set up,
//! run by ngspice away from the window, its signals plotted with a cursor that reads them, and the
//! voltages of an operating point written beside the nets on the sheets. What `crates/spice`
//! works out is only shown here.
//!
//! - `setup`: the analyses and the boxes of their settings, kept in KiCad's simulator workbook
//! - `running`: running the analysis, and taking in what it found
//! - `panel`: the panel: the choice of analysis, its settings, the signals and their figures
//! - `plot`: the chart of the signals, against time, frequency or a swept source

mod panel;
mod plot;
mod running;
mod setup;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use ecad_spice::{Analysis, Results, Setting};
use gpui::{Context, Task};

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
    /// Where the cursor is, from 0 at the left of the plot to 1.
    pub cursor: Option<f64>,
}

/// A run going on. Dropping it, by a new run, Stop or another project, ends ngspice.
struct Running {
    _task: Task<()>,
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What one run found.
pub(crate) struct Ran {
    pub analysis: Analysis,
    pub results: Results,
    /// KiCad's name of each vector of the results, in their order.
    pub signals: Vec<String>,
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
            workbook: None,
            unread: None,
            running: None,
            ran: None,
            failed: None,
            plotted: Default::default(),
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
}
