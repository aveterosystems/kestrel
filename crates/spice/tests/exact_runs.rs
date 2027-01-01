//! Noise, sweeps and Monte Carlo on small schematics whose answers are known exactly: the thermal
//! noise of a resistor, √(4kTR); an RC's noise over a band, which tends to √(kT/C); an RC's
//! corner moving with R; and a divider's spread against the law of propagation of uncertainty.

mod common;

use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use common::netlist_of;
use common::sheet::{Part, write};
use ecad_spice::runs::{Distribution, Spacing, Sweep, Tunable, Varied, corners, draws, run_each, spread};
use ecad_spice::{Analysis, Netlist, Results, Scale, run};

/// Boltzmann's constant, the SI value since 2019, in J/K.
const BOLTZMANN: f64 = 1.380_649e-23;
/// ngspice simulates at 27 °C unless told otherwise.
const KELVIN: f64 = 300.15;

fn part<'a>(reference: &'a str, value: &'a str, nets: [&'a str; 2]) -> Part<'a> {
    Part {
        reference,
        value,
        nets,
        fields: &[],
    }
}

fn ac_source() -> Part<'static> {
    Part {
        fields: &[("Sim.Device", "V"), ("Sim.Type", "DC"), ("Sim.Params", "dc=0 ac=1")],
        ..part("V1", "", ["in", "0"])
    }
}

fn netlist(name: &str, parts: &[Part]) -> (Netlist, PathBuf) {
    let path = write(name, parts, &[]);
    let netlist = netlist_of(&path);
    assert!(netlist.problems.is_empty(), "{:?}", netlist.problems);
    (netlist, path.parent().unwrap().join("run"))
}

fn noise(points: &str, stop: &str) -> String {
    let noise = Analysis::Noise {
        output: "/out".into(),
        reference: String::new(),
        source: "V1".into(),
        scale: Scale::Decade,
        points: points.into(),
        start: "1".into(),
        stop: stop.into(),
    };
    noise.command().unwrap()
}

fn total(results: &Results, name: &str) -> f64 {
    let found = results.totals.iter().find(|t| t.name == name);
    found
        .unwrap_or_else(|| panic!("no {name} in {:?}", results.totals))
        .values[0]
}

#[test]
#[ignore = "needs ngspice"]
fn a_resistor_has_its_thermal_noise() {
    let parts = [
        ac_source(),
        part("R1", "1k", ["in", "out"]),
        part("C1", "1n", ["out", "0"]),
    ];
    let (netlist, folder) = netlist("noise-r", &parts);
    let results = run::run(
        &netlist.text(Some(&noise("100", "1Meg"))),
        &folder,
        &AtomicBool::new(false),
    )
    .unwrap();
    let density = results.vector("onoise_spectrum").unwrap();
    let exact = (4.0 * BOLTZMANN * KELVIN * 1e3).sqrt();
    // At 1 Hz the capacitor is open, so all of R1's noise is at the output.
    println!("1k at 1 Hz: {} V/√Hz, exact {exact}", density.values[0]);
    assert!((density.values[0] / exact - 1.0).abs() < 1e-6, "{}", density.values[0]);
    // Its input-referred noise is the same, as the gain at 1 Hz is 1.
    let input = results.vector("inoise_spectrum").unwrap();
    assert!((input.values[0] / exact - 1.0).abs() < 1e-6, "{}", input.values[0]);
}

#[test]
#[ignore = "needs ngspice"]
fn an_rc_has_kt_over_c_over_its_band() {
    let parts = [
        ac_source(),
        part("R1", "1k", ["in", "out"]),
        part("C1", "1n", ["out", "0"]),
    ];
    let (netlist, folder) = netlist("noise-rc", &parts);
    let text = netlist.text(Some(&noise("1000", "1Meg")));
    let once = run::run(&text, &folder, &AtomicBool::new(false)).unwrap();
    // ∫ 4kTR / (1 + (f/fc)²) df from f1 to f2 = (kT/C)(2/π)(atan(f2/fc) − atan(f1/fc)).
    let corner = 1.0 / (2.0 * PI * 1e3 * 1e-9);
    let band = (1e6f64 / corner).atan() - (1.0f64 / corner).atan();
    let exact = (BOLTZMANN * KELVIN / 1e-9 * 2.0 / PI * band).sqrt();
    let found = total(&once, "onoise_total");
    println!(
        "RC 1 Hz to 1 MHz: {found} V, exact {exact}; √(kT/C) {}",
        (BOLTZMANN * KELVIN / 1e-9).sqrt()
    );
    assert!((found / exact - 1.0).abs() < 1e-5, "{found}");
    // The same through a control script, as sweeps run it.
    let each = run_each(&text, &[vec![]], true, &folder, &AtomicBool::new(false), &|_| ()).unwrap();
    assert_eq!(total(&each[0], "onoise_total"), found);
    for vector in &once.vectors {
        assert_eq!(each[0].vector(&vector.name), Some(vector));
    }
}

#[test]
#[ignore = "needs ngspice"]
fn an_rc_corner_moves_with_r() {
    let parts = [
        ac_source(),
        part("R1", "1k", ["in", "out"]),
        part("C1", "159.155n", ["out", "0"]),
    ];
    let (netlist, folder) = netlist("sweep-rc", &parts);
    let ac = Analysis::Ac {
        scale: Scale::Decade,
        points: "100".into(),
        start: "10".into(),
        stop: "100k".into(),
    };
    let sweep = Sweep {
        part: "R1".into(),
        spacing: Spacing::List,
        list: "1k 2k 4k".into(),
        ..Sweep::default()
    };
    let values = sweep.values().unwrap();
    let resistor = Tunable::find(&netlist, &sweep.part).unwrap();
    let runs: Vec<Vec<String>> = values.iter().map(|v| vec![resistor.alter(*v)]).collect();
    let text = netlist.text(Some(&ac.command().unwrap()));
    let all = run_each(&text, &runs, false, &folder, &AtomicBool::new(false), &|_| ()).unwrap();
    for (r, results) in values.iter().zip(&all) {
        let corner = 1.0 / (2.0 * PI * r * 159.155e-9);
        let out = results.vector("v(/out)").unwrap();
        for (at, f) in results.scale.values.iter().enumerate() {
            let exact = 1.0 / (1.0 + (f / corner).powi(2)).sqrt();
            assert!((out.magnitude(at) - exact).abs() < 1e-9, "R {r}, {f} Hz");
        }
        let found = minus_3_db(results);
        println!("R {r}: corner {found} Hz, exact {corner}");
        assert!((found / corner - 1.0).abs() < 1e-4, "R {r}: {found} Hz, not {corner}");
    }
}

/// Where the gain falls through −3.0103 dB, between the points on each side on a log scale.
fn minus_3_db(results: &Results) -> f64 {
    let out = results.vector("v(/out)").unwrap();
    let f = &results.scale.values;
    let half = -10.0 * 2f64.log10();
    let at = (0..f.len()).find(|at| out.decibels(*at) < half).unwrap();
    let (g0, g1) = (out.decibels(at - 1), out.decibels(at));
    let share = (half - g0) / (g1 - g0);
    10f64.powf(f[at - 1].log10() + share * (f[at].log10() - f[at - 1].log10()))
}

fn divider(name: &str) -> (Netlist, PathBuf, Vec<Varied>) {
    let tolerant = [("Tolerance", "±1%")];
    let parts = [
        part("V1", "10", ["in", "0"]),
        Part {
            fields: &tolerant,
            ..part("R1", "1k", ["in", "out"])
        },
        Part {
            fields: &tolerant,
            ..part("R2", "1k", ["out", "0"])
        },
    ];
    let (netlist, folder) = netlist(name, &parts);
    let varied = Varied::all(&netlist);
    (netlist, folder, varied)
}

fn outputs(netlist: &Netlist, folder: &std::path::Path, varied: &[Varied], values: &[Vec<f64>]) -> Vec<f64> {
    let runs: Vec<Vec<String>> = values
        .iter()
        .map(|run| varied.iter().zip(run).map(|(p, v)| p.part.alter(*v)).collect())
        .collect();
    let all = run_each(
        &netlist.text(Some(".op")),
        &runs,
        false,
        folder,
        &AtomicBool::new(false),
        &|_| (),
    )
    .unwrap();
    all.iter().map(|r| r.vector("v(/out)").unwrap().values[0]).collect()
}

#[test]
#[ignore = "needs ngspice"]
fn a_dividers_spread_is_that_of_the_law_of_propagation() {
    let (netlist, folder, varied) = divider("divider-spread");
    assert_eq!(varied.iter().map(|v| v.tolerance).collect::<Vec<_>>(), [10.0, 10.0]);
    // Vout = V R2 / (R1 + R2); ∂Vout/∂R1 = −∂Vout/∂R2 = −V R2 / (R1 + R2)² = −2.5 mV/Ω at 1k and 1k.
    let sensitivity = 10.0 * 1e3 / 4e6;
    for (distribution, deviation_of_r) in [
        (Distribution::Uniform, 10.0 / 3f64.sqrt()),
        (Distribution::Gaussian, 10.0 / 3.0),
    ] {
        let exact = 2f64.sqrt() * sensitivity * deviation_of_r;
        let mut errors = vec![];
        for runs in [100, 400, 1600] {
            // The error of the mean over many seeds, which falls as 1/√N.
            let mut squares = 0.0;
            let seeds = 32;
            for seed in 0..seeds {
                let found = spread(&outputs(
                    &netlist,
                    &folder,
                    &varied,
                    &draws(&varied, runs, distribution, seed),
                ))
                .unwrap();
                squares += (found.mean - 5.0).powi(2);
                // Within five standard errors of the sample deviation.
                let error = exact * 5.0 / (2.0 * runs as f64).sqrt();
                assert!(
                    (found.deviation - exact).abs() < error,
                    "{distribution:?} N {runs}: {found:?}, not {exact}"
                );
            }
            let (rms, expected) = ((squares / seeds as f64).sqrt(), exact / (runs as f64).sqrt());
            println!("{distribution:?} N {runs}: rms error of the mean {rms:.3e} V, σ/√N {expected:.3e} V");
            // 32 seeds know the error to about 12 %; this is three times that.
            assert!(
                (rms / expected - 1.0).abs() < 0.4,
                "{distribution:?} N {runs}: {rms}, not {expected}"
            );
            errors.push(rms);
        }
        let ratio = errors[0] / errors[2];
        println!("{distribution:?}: 16 times the runs, {ratio:.2} times less error");
    }
}

#[test]
#[ignore = "needs ngspice"]
fn a_dividers_worst_case_is_at_its_corners() {
    let (netlist, folder, varied) = divider("divider-corners");
    let found = outputs(&netlist, &folder, &varied, &corners(&varied).unwrap());
    let found = spread(&found).unwrap();
    // 10 × 990 / (1010 + 990) and 10 × 1010 / (990 + 1010).
    println!("worst case: {} V to {} V", found.lowest, found.highest);
    assert!(
        (found.lowest - 4.95).abs() < 1e-9 && (found.highest - 5.05).abs() < 1e-9,
        "{found:?}"
    );
}

#[test]
#[ignore = "needs ngspice"]
fn a_tuned_source_changes_the_operating_point() {
    let (netlist, folder, _) = divider("divider-tuned");
    let source = Tunable::find(&netlist, "V1").unwrap();
    assert_eq!((source.value, source.unit, source.range()), (10.0, "V", [5.0, 20.0]));
    let found = run_each(
        &netlist.text(Some(".op")),
        &[vec![source.alter(20.0)]],
        false,
        &folder,
        &AtomicBool::new(false),
        &|_| (),
    )
    .unwrap();
    assert_eq!(found[0].vector("v(/out)").unwrap().values, [10.0]);
}

#[test]
fn parts_that_cant_be_tuned_are_refused() {
    let (netlist, _, _) = divider("divider-refused");
    assert!(
        Tunable::find(&netlist, "R9")
            .unwrap_err()
            .contains("isn't in the circuit")
    );
    let resistor = Tunable::find(&netlist, "r1").unwrap();
    assert_eq!(resistor.alter(2200.0), "alter @R1=2.2e3");
    assert!(resistor.check(0.0).is_err());
    let path = write(
        "untunable",
        &[part("V1", "SIN(0 1 1k)", ["in", "0"]), part("R1", "{2*a}", ["in", "0"])],
        &[],
    );
    let netlist = netlist_of(&path);
    assert!(Tunable::find(&netlist, "V1").unwrap_err().contains("can't be tuned"));
    // An expression is a behavioural resistor, which KiCad doesn't tune either.
    assert!(Tunable::find(&netlist, "R1").is_err());
}
