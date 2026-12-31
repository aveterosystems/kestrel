//! Running the analysis chosen: the netlist of the schematic as it stands, unsaved edits and all,
//! handed to ngspice behind the window, and what it found taken in.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use std::time::Duration;

use ecad_spice::{Netlist, Project, STOPPED, engineering, netlist::spice_name, runs::Spacing};
use gpui::Context;

use super::{Ran, Way};
use crate::{background::in_background, checks::schematic::simulation_project, workspace::Workspace};

impl Workspace {
    /// Runs the analysis chosen the way chosen, unless its settings don't fit together.
    pub(crate) fn run_circuit(&mut self, cx: &mut Context<Self>) {
        let analysis = self.circuit.analysis().clone();
        if let Some(why) = analysis.command().err().or_else(|| self.circuit.ways.refused()) {
            return self.flash(why, cx);
        }
        if let Err(why) = self.save_circuit_setup(analysis.index()) {
            self.flash(why, cx);
        }
        self.keep_circuit_ways(cx);
        let plan = self.circuit.ways.plan(&analysis);
        let way = self.circuit.ways.chosen;
        let logarithmic = self.circuit.ways.sweep.spacing == Spacing::Logarithmic;
        let design = self.design.clone();
        let state = self.schematic_state();
        let project = simulation_project(&design).unwrap_or_else(|| Project {
            folder: std::env::temp_dir(),
            shared_symbols: None,
        });
        // A folder for each run, as a stopped one may still be ending while the next begins.
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let number = RUNS.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("kestrel-circuit-{}-{number}", std::process::id()));
        let stop = Arc::new(AtomicBool::new(false));
        let (done, count) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (asked_to_stop, done_so_far, counted) = (stop.clone(), done.clone(), count.clone());
        let work = move || {
            let netlist = Netlist::read(&design.schematic, &design.nets, &project);
            let stopping: Vec<&str> = netlist.problems.iter().filter(|p| p.stops).map(|p| &*p.text).collect();
            if !stopping.is_empty() {
                return Err(stopping.join(" "));
            }
            counted.store(plan.count(&netlist)?, Ordering::Relaxed);
            let tell = |runs: usize| done_so_far.store(runs, Ordering::Relaxed);
            let found = plan.run(&netlist, &folder, &asked_to_stop, &tell);
            let _ = std::fs::remove_dir_all(&folder);
            let found = found?;
            let vectors = &found.runs[0].vectors;
            let signals = vectors.iter().map(|v| netlist.signal(&v.name)).collect();
            let of_the_schematic = vectors.iter().filter(|v| netlist.is_on_schematic(&v.name));
            let listed = of_the_schematic.map(|v| netlist.signal(&v.name)).collect();
            let problems = netlist.problems.iter().map(|p| p.text.clone()).collect();
            let voltages = match way {
                Way::Once => voltages(&design.nets, &found.runs[0]),
                _ => BTreeMap::new(),
            };
            Ok(Ran {
                analysis,
                way,
                logarithmic,
                found,
                signals,
                listed,
                state,
                netlist: Arc::new(netlist),
                voltages,
                problems,
            })
        };
        self.circuit.failed = None;
        let task = cx.spawn(async move |this, cx| {
            let Ok(task) = this.update(cx, |_, cx| in_background(work, cx)) else {
                return;
            };
            let ran = task
                .await
                .unwrap_or_else(|| Err("The simulation stopped on a fault.".into()));
            let _ = this.update(cx, |this, cx| this.circuit_ran(ran, cx));
        });
        // While it runs, the panel says how far it is.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        self.circuit.running = Some(super::Running {
            _task: task,
            _ticker: ticker,
            stop,
            done,
            count,
        });
        cx.notify();
    }

    /// Ends the run going on. What the last one found stays.
    pub(crate) fn stop_circuit(&mut self, cx: &mut Context<Self>) {
        if self.circuit.running.take().is_some() {
            self.circuit.failed = Some(STOPPED.into());
        }
        cx.notify();
    }

    fn circuit_ran(&mut self, ran: Result<Ran, String>, cx: &mut Context<Self>) {
        self.circuit.running = None;
        match ran {
            Ok(ran) => {
                let chosen = ran.analysis.index();
                self.plot_what_was_found(&ran, cx);
                // Running again what was run, as tuning does, keeps the reading where it was.
                let same = self
                    .circuit
                    .ran
                    .as_ref()
                    .is_some_and(|old| old.analysis.index() == chosen);
                if !same {
                    self.circuit.cursor = None;
                }
                self.circuit.ran = Some(Arc::new(ran));
            }
            Err(why) => (self.circuit.ran, self.circuit.failed) = (None, Some(why)),
        }
        self.follow_sheet_style(cx);
        cx.notify();
    }

    /// Takes the signals that were chosen and not found out of the plot, and says so. With none left, plots the noise or
    /// the first few voltages.
    fn plot_what_was_found(&mut self, ran: &Ran, cx: &mut Context<Self>) {
        let chosen = ran.analysis.index();
        let before = self.circuit.plotted[chosen].clone();
        let (mut plotted, mut lost) = (vec![], vec![]);
        for signal in &before {
            // By the name it was found under, as other programs write a workbook in other letters.
            match ran.signals.iter().find(|s| s.eq_ignore_ascii_case(signal)) {
                Some(found) => plotted.push(found.clone()),
                None => lost.push(signal.clone()),
            }
        }
        if !lost.is_empty() {
            self.flash(format!("Not in the results: {}.", lost.join(", ")), cx);
        }
        if plotted.is_empty() && ran.results().plot.starts_with("Noise") {
            let noise = ran.signals.iter().filter(|s| s.ends_with("noise_spectrum"));
            plotted = noise.cloned().collect();
        }
        if plotted.is_empty() {
            // The first few voltages of nets, labelled ones first, as nothing was chosen.
            let nets = ran.listed.iter().filter(|s| s.starts_with("V("));
            let (labelled, others): (Vec<_>, Vec<_>) = nets.partition(|s| s.starts_with("V(/"));
            plotted = labelled.into_iter().chain(others).take(3).cloned().collect();
        }
        self.circuit.plotted[chosen] = plotted;
        if self.circuit.plotted[chosen] != before
            && let Err(why) = self.save_circuit_setup(chosen)
        {
            self.flash(why, cx);
        }
    }

    /// The voltages of the operating point, to stand beside the nets on the sheets.
    pub(crate) fn circuit_readings(&self) -> Option<Arc<BTreeMap<Arc<str>, String>>> {
        let ran = self.circuit.ran.as_ref().filter(|_| self.circuit_shown())?;
        let shown = ran
            .voltages
            .iter()
            .map(|(net, volts)| (net.clone(), engineering(*volts, "V")));
        (!ran.voltages.is_empty()).then(|| Arc::new(shown.collect()))
    }
}

/// Each net's voltage by its name on the schematic, when the results are of one operating point.
fn voltages(nets: &ecad_nets::Nets, results: &ecad_spice::Results) -> BTreeMap<Arc<str>, f64> {
    if !results.scale.values.is_empty() {
        return BTreeMap::new();
    }
    let mut unconnected = 0;
    let named = nets.all().map(|net| nets.name(net)).filter_map(|name| {
        let node = spice_name(name, &mut unconnected).to_lowercase();
        let volts = if node == "0" {
            0.0
        } else {
            results.vector(&format!("v({node})"))?.values.first().copied()?
        };
        Some((Arc::from(name), volts))
    });
    named.collect()
}
