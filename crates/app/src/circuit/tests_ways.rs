//! Sweeps, Monte Carlo, worst case and tuning in the window: what each way asks for, what it
//! plots, and that its settings are kept in the project's own file.

use ecad_spice::{
    Analysis, Results, Vector,
    runs::{Distribution, Found, Mode, Spacing},
};
use gpui::TestAppContext;

use super::{Ran, Way, Ways, tests::Folder, tuning::Tuner};
use crate::{example, workspace::tests::open};

fn transient(scale: Vec<f64>, out: Vec<f64>) -> Results {
    let vector = |name: &str, values| Vector {
        name: name.into(),
        unit: "voltage".into(),
        values,
        imaginary: vec![],
    };
    Results {
        plot: "Transient Analysis".into(),
        scale: vector("time", scale),
        vectors: vec![vector("v(/out)", out)],
        totals: vec![],
    }
}

fn ran(way: Way, runs: Vec<Results>, labels: Vec<String>) -> Ran {
    Ran {
        analysis: Analysis::new(3),
        way,
        logarithmic: false,
        found: Found {
            runs,
            labels,
            ..Found::default()
        },
        signals: vec!["V(/out)".into()],
        listed: vec!["V(/out)".into()],
        schematic: Default::default(),
        netlist: Default::default(),
        voltages: Default::default(),
        problems: vec![],
    }
}

#[test]
fn each_way_asks_for_its_runs() {
    let mut ways = Ways::default();
    ways.tuners.push(Tuner {
        reference: "R1".into(),
        value: 2e3,
        range: [500., 2e3],
        unit: "Ω",
    });
    assert_eq!(ways.plan(&Analysis::new(0)).mode, Mode::Once);
    assert_eq!(ways.plan(&Analysis::new(0)).tuned, [("R1".to_owned(), 2e3)]);
    ways.chosen = Way::Sweep;
    assert!(ways.refused().unwrap().contains("Name the part"));
    ways.set(super::ways::Entry::Part, "C1").unwrap();
    assert!(ways.set(super::ways::Entry::From, "abc").is_err());
    ways.set(super::ways::Entry::From, "1n").unwrap();
    ways.set(super::ways::Entry::To, "10n").unwrap();
    assert_eq!(ways.refused(), None);
    ways.chosen = Way::MonteCarlo;
    assert!(ways.set(super::ways::Entry::Runs, "1").is_err());
    assert!(ways.set(super::ways::Entry::Seed, "-1").is_err());
    let Mode::MonteCarlo {
        runs,
        distribution,
        seed,
    } = ways.plan(&Analysis::new(0)).mode
    else {
        panic!("not Monte Carlo")
    };
    assert_eq!((runs.as_str(), distribution, seed), ("100", Distribution::Uniform, 1));
}

#[gpui::test]
fn a_sweep_plots_a_trace_for_each_step(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, _| {
        this.circuit.plotted[3] = vec!["V(/out)".into()];
        let runs = (1..=3).map(|n| transient(vec![0., 1.], vec![0., n as f64])).collect();
        let labels = (1..=3).map(|n| format!("R1 = {n}.00 kΩ")).collect();
        let plots = this.circuit_plots(&ran(Way::Sweep, runs, labels));
        let names: Vec<&str> = plots[0].traces.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["R1 = 1.00 kΩ V(/out)", "R1 = 2.00 kΩ V(/out)", "R1 = 3.00 kΩ V(/out)"]
        );
        // The legend names the signal once, and says which step is which.
        let legend: Vec<_> = plots[0].traces.iter().filter_map(|t| t.legend.clone()).collect();
        assert_eq!(legend, ["V(/out)"]);
        assert_eq!(plots[0].note.as_deref(), Some("R1 = 1.00 kΩ faint to 3.00 kΩ strong"));
        // The first step is faintest.
        assert!(plots[0].traces[0].colour.a < plots[0].traces[2].colour.a);
        let (_, read) = plots[0].read(1.);
        assert_eq!(read.iter().map(|r| r.1).collect::<Vec<_>>(), [1., 2., 3.]);
    });
}

#[gpui::test]
fn monte_carlo_plots_the_envelope_of_its_runs(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, _| {
        this.circuit.plotted[3] = vec!["V(/out)".into()];
        // Runs of other time steps, as transients have.
        let runs = vec![
            transient(vec![0., 1., 2.], vec![1., 1., 1.]),
            transient(vec![0., 2.], vec![0., 4.]),
        ];
        let plots = this.circuit_plots(&ran(Way::MonteCarlo, runs, vec!["Run 1".into(), "Run 2".into()]));
        let read: Vec<&_> = plots[0].traces.iter().filter(|t| t.read).collect();
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].values, [0., 1., 1.]);
        assert_eq!(read[1].values, [1., 2., 4.]);
        assert_eq!(plots[0].traces.len(), 4, "each run drawn faintly too");
        let legend: Vec<_> = plots[0].traces.iter().filter_map(|t| t.legend.clone()).collect();
        assert_eq!(legend, ["V(/out)"], "one name for the pair of envelope lines");
        assert_eq!(plots[0].note.as_deref(), Some("Lowest and highest of 2 runs"));
    });
}

#[gpui::test]
fn ways_and_tuners_are_kept_in_the_project_file(cx: &mut TestAppContext) {
    let folder = Folder::new("ways");
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| {
        folder.follow(this);
        this.circuit.ways.chosen = Way::Sweep;
        this.circuit.ways.sweep.part = "R1".into();
        this.circuit.ways.sweep.spacing = Spacing::Logarithmic;
        this.circuit.ways.tuners.push(Tuner {
            reference: "C1".into(),
            value: 1e-9,
            range: [0.5e-9, 2e-9],
            unit: "F",
        });
        this.keep_circuit_ways(cx);
        let kept = this.circuit.ways.clone();
        this.circuit.ways = Ways::default();
        folder.follow(this);
        assert_eq!(this.circuit.ways, kept);
        assert!(folder.0.join("t.kestrel").exists());
    });
}

#[gpui::test]
fn a_tuner_runs_again_only_once_it_rests(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| {
        this.circuit.ways.tuners.push(Tuner {
            reference: "R1".into(),
            value: 1e3,
            range: [500., 2e3],
            unit: "Ω",
        });
        this.tune(0, 1.5e3, cx);
        assert_eq!(this.circuit.ways.tuners[0].value, 1.5e3);
        assert!(this.circuit.tuning.is_some());
        assert!(!this.circuit.is_running(), "not while it moves");
        this.tune(5, 1.0, cx);
    });
}
