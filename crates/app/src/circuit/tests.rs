//! Circuit simulation in the window.

use std::{path::PathBuf, sync::Arc};

use ecad_spice::{Analysis, Results, Scale, Setting, Vector};
use gpui::TestAppContext;

use super::Ran;
use crate::{
    design::demands::Demands,
    example,
    workspace::{Workspace, tests::open},
};

const WORKBOOK: &str = r#"{"version": 7, "tabs": [
    {"analysis": "AC", "commands": [".ac dec 20 10 100k", ".save all"],
     "traces": [{"signal": "V(/out)", "trace_type": 1032, "color": "rgb(228, 26, 28)"}]},
    {"analysis": "TRAN", "commands": [".tran 1u 2m"], "traces": []}]}"#;

/// A folder for the project's files, which goes afterwards.
pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub(super) fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-circuit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn workbook(&self) -> PathBuf {
        self.0.join("t.wbk")
    }

    /// Points the workspace at this folder's project and reads its settings afresh.
    pub(super) fn follow(&self, this: &mut Workspace) {
        let demands = Demands {
            top_sheet: Some(self.0.join("t.kicad_sch")),
            ..Demands::default()
        };
        Arc::make_mut(&mut this.design).demands = Arc::new(demands);
        this.circuit.workbook = None;
        this.circuit_follows_project();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[gpui::test]
fn settings_come_from_the_workbook_and_go_back_to_it(cx: &mut TestAppContext) {
    let folder = Folder::new("kept");
    std::fs::write(folder.workbook(), WORKBOOK).unwrap();
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, _| {
        folder.follow(this);
        assert_eq!(this.circuit.chosen, 2, "the first tab is chosen");
        let ac = Analysis::Ac {
            scale: Scale::Decade,
            points: "20".into(),
            start: "10".into(),
            stop: "100k".into(),
        };
        assert_eq!(this.circuit.analyses[2], ac);
        assert_eq!(this.circuit.plotted[2], ["V(/out)"]);
        assert_eq!(this.circuit.analyses[3].settings()[1].1, "2m");

        this.circuit.analyses[2].set(Setting::Stop, "1Meg").unwrap();
        this.save_circuit_setup(2).unwrap();
        this.circuit.analyses[2] = Analysis::new(2);
        folder.follow(this);
        assert_eq!(this.circuit.analyses[2].settings().last().unwrap().1, "1Meg");
        assert_eq!(this.circuit.plotted[2], ["V(/out)"]);
        assert_eq!(this.circuit.analyses[3].settings()[1].1, "2m", "the other tab stays");
    });
}

#[gpui::test]
fn a_damaged_workbook_isnt_written_over(cx: &mut TestAppContext) {
    let folder = Folder::new("damaged");
    std::fs::write(folder.workbook(), "{ not json").unwrap();
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, _| {
        folder.follow(this);
        assert!(this.circuit.unread.is_some());
        this.save_circuit_setup(0).unwrap();
    });
    assert_eq!(std::fs::read_to_string(folder.workbook()).unwrap(), "{ not json");
}

#[gpui::test]
fn operating_point_voltages_stand_on_the_sheet_only_while_the_circuit_is_shown(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, _| {
        let scale = Vector {
            name: String::new(),
            unit: String::new(),
            values: vec![],
            imaginary: vec![],
        };
        let results = Results {
            plot: "Operating Point".into(),
            scale,
            vectors: vec![],
            totals: vec![],
        };
        let voltages = [(Arc::from("/out"), 7.5), (Arc::from("GND"), 0.0)].into();
        let ran = Ran {
            analysis: Analysis::new(0),
            way: super::Way::Once,
            logarithmic: false,
            found: ecad_spice::runs::Found {
                runs: vec![results],
                ..Default::default()
            },
            signals: vec![],
            voltages,
            problems: vec![],
        };
        this.circuit.ran = Some(Arc::new(ran));
        this.circuit.shown = true;
        let readings = this.circuit_readings().unwrap();
        assert_eq!(readings.get("/out").map(String::as_str), Some("7.50 V"));
        assert_eq!(readings.get("GND").map(String::as_str), Some("0 V"));
        this.circuit.shown = false;
        assert_eq!(this.circuit_readings().is_some(), !this.design.has_board);
    });
}

#[test]
fn phases_pass_a_whole_turn_without_a_jump() {
    let mut phases = [-170., 175., 160., 140., -170.];
    super::axes::unwrap(&mut phases);
    assert_eq!(phases, [-170., -185., -200., -220., -170.]);
}

#[test]
fn the_figures_of_a_scale_are_round_and_short() {
    assert_eq!(super::axes::round(1000., "Hz"), "1 kHz");
    assert_eq!(super::axes::round(-50., "dB"), "-50 dB");
    assert_eq!(super::axes::round(2.5e-3, "s"), "2.5 ms");
    assert_eq!(super::axes::ticks(0., 9.), [0., 2., 4., 6., 8.]);
}

#[gpui::test]
fn stop_and_another_project_end_the_run(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let folder = Folder::new("stopped");
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| {
        let run = |this: &mut Workspace, cx: &mut gpui::Context<Workspace>| {
            let stop = Arc::new(AtomicBool::new(false));
            let task = cx.spawn(async |_, _| {});
            this.circuit.running = Some(super::Running {
                _task: task,
                _ticker: cx.spawn(async |_, _| {}),
                stop: stop.clone(),
                done: Arc::default(),
                count: Arc::default(),
            });
            stop
        };
        let stop = run(this, cx);
        this.stop_circuit(cx);
        assert!(stop.load(Ordering::Relaxed));
        assert_eq!(this.circuit.failed.as_deref(), Some(ecad_spice::STOPPED));
        assert!(!this.circuit.is_running());

        let stop = run(this, cx);
        let next = run(this, cx);
        assert!(stop.load(Ordering::Relaxed), "a new run stops the old one");
        folder.follow(this);
        assert!(next.load(Ordering::Relaxed), "another project stops it");
    });
}

#[test]
fn signals_inside_a_model_are_left_out() {
    let of = super::panel::of_the_schematic;
    assert!(of("V(/lowpass)") && of("I(R1)") && of("V(Net-_U1-+_)"));
    assert!(!of("V(xu1.4)") && !of("I(xu1:45)"));
}
