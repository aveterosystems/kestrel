//! Circuits whose answers are known exactly, from a schematic to ngspice's results: a divider,
//! an RC low-pass in AC and against time, and a series RLC at resonance.

mod common;

use std::f64::consts::PI;

use common::netlist_of;
use common::sheet::{Part, write};
use ecad_spice::{Analysis, Results, run};

const NEEDS: &str = "needs ngspice";

fn simulate(name: &str, parts: &[Part], command: &str) -> Results {
    let path = write(name, parts, &[]);
    let netlist = netlist_of(&path);
    assert!(netlist.problems.is_empty(), "{:?}", netlist.problems);
    let text = netlist.text(Some(command));
    run::run(&text, &path.parent().unwrap().join("run"), &Default::default()).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn part<'a>(reference: &'a str, value: &'a str, nets: [&'a str; 2]) -> Part<'a> {
    Part {
        reference,
        value,
        nets,
        fields: &[],
    }
}

#[test]
fn options_written_with_the_sheet_analysis_stay_when_another_is_chosen() {
    let path = write(
        "options",
        &[part("V1", "10", ["in", "0"]), part("R1", "1k", ["in", "0"])],
        &[".tran 1u 1m\\n.option reltol=0.01"],
    );
    let text = netlist_of(&path).text(Some(".op"));
    assert!(text.contains(".option reltol=0.01\n"), "{text}");
    assert!(!text.contains(".tran"), "{text}");
}

#[test]
fn a_divider_is_written_as_kicad_writes_it() {
    let path = write(
        "divider-netlist",
        &[part("V1", "10", ["in", "0"]), part("R1", "1k", ["in", "out"])],
        &[".op"],
    );
    let text = netlist_of(&path).text(None);
    assert!(text.contains("V1 /in 0 DC 10 \n"), "{text}");
    assert!(text.contains("R1 /in /out 1k\n"), "{text}");
    assert!(text.contains(".op\n"), "{text}");
}

#[test]
#[ignore = "needs ngspice"]
fn divider_operating_point() {
    let parts = [
        part("V1", "10", ["in", "0"]),
        part("R1", "1k", ["in", "out"]),
        part("R2", "3k", ["out", "0"]),
    ];
    let command = Analysis::new(0).command().unwrap();
    let results = simulate("divider", &parts, &command);
    let out = results.vector("v(/out)").expect(NEEDS).values[0];
    // 10 V * 3k / (1k + 3k)
    println!("divider: {out} V");
    assert!((out - 7.5).abs() < 1e-9, "{out}");
    assert_eq!(results.vector("v(/in)").unwrap().values, [10.0]);
    let through = results.vector("i(r2)").unwrap().values[0];
    assert!((through - 2.5e-3).abs() < 1e-12, "{through}");
    let current = results.vector("i(v1)").unwrap().values[0];
    assert!((current + 2.5e-3).abs() < 1e-12, "{current}");
}

#[test]
#[ignore = "needs ngspice"]
fn a_tolerance_or_rating_in_the_value_changes_nothing() {
    let at_1_khz = |name: &str, r: &str, c: &str, l: &str| {
        let parts = [
            part("V1", "AC 1", ["in", "0"]),
            part("R1", r, ["in", "a"]),
            part("L1", l, ["a", "out"]),
            part("C1", c, ["out", "0"]),
        ];
        let results = simulate(name, &parts, ".ac lin 1 1k 1k");
        results.vector("v(/out)").expect(NEEDS).values.clone()
    };
    let plain = at_1_khz("bare-values", "1k", "100n", "1m");
    assert_eq!(at_1_khz("tolerances", "1k 5%", "100n 10%", "1m 20%"), plain);
    assert_eq!(at_1_khz("ratings", "1k 1/4W", "100n/50V", "1m 2A"), plain);
}

#[test]
fn a_potentiometer_reads_its_value_as_a_resistor_does() {
    for value in ["10k", "10k 10%"] {
        let fields = [("Sim.Device", "R"), ("Sim.Type", "POT")];
        let pot = Part {
            fields: &fields,
            ..part("RV1", value, ["in", "0"])
        };
        let text = netlist_of(&write("potentiometer", &[pot], &[])).text(None);
        assert!(text.contains("potentiometer( r=10k )"), "{value}: {text}");
    }
}

/// R = 1k and this C put the corner at 1 kHz. KiCad writes values to six figures, as here.
const CORNER_C: f64 = 159.155e-9;

#[test]
#[ignore = "needs ngspice"]
fn rc_low_pass_corner() {
    let source = Part {
        fields: &[("Sim.Device", "V"), ("Sim.Type", "DC"), ("Sim.Params", "dc=0 ac=1")],
        ..part("V1", "", ["in", "0"])
    };
    let parts = [
        source,
        part("R1", "1k", ["in", "out"]),
        part("C1", "159.155n", ["out", "0"]),
    ];
    let results = simulate("rc-ac", &parts, &Analysis::new(2).command().unwrap());
    let out = results.vector("v(/out)").unwrap();
    let corner = 1.0 / (2.0 * PI * 1e3 * CORNER_C);
    let frequencies = &results.scale.values;
    for (at, f) in frequencies.iter().enumerate() {
        // H = 1/(1 + j f/fc)
        let (decibels, phase) = (
            -10.0 * (1.0 + (f / corner).powi(2)).log10(),
            -(f / corner).atan().to_degrees(),
        );
        assert!(
            (out.decibels(at) - decibels).abs() < 1e-6,
            "{f} Hz: {} dB, not {decibels}",
            out.decibels(at)
        );
        assert!(
            (out.phase(at) - phase).abs() < 1e-6,
            "{f} Hz: {}°, not {phase}",
            out.phase(at)
        );
    }
    let at = frequencies.iter().position(|f| (f - 1000.0).abs() < 1e-6).unwrap();
    assert!((corner - 1000.0).abs() < 0.01, "{corner}");
    println!("RC corner {corner} Hz: {} dB, {}°", out.decibels(at), out.phase(at));
    assert!((out.decibels(at) + 3.0103).abs() < 1e-4, "{}", out.decibels(at));
    assert!((out.phase(at) + 45.0).abs() < 1e-3, "{}", out.phase(at));
}

#[test]
#[ignore = "needs ngspice"]
fn rc_step_reaches_63_percent_at_rc() {
    let params = "y1=0 y2=1 td=0 tr=1n tf=1n tw=1 per=2";
    let source = Part {
        fields: &[("Sim.Device", "V"), ("Sim.Type", "PULSE"), ("Sim.Params", params)],
        ..part("V1", "", ["in", "0"])
    };
    // RC = 1k × 1u = 1 ms; 1 µs steps at most, so the point at 1 ms is close to exact.
    let parts = [source, part("R1", "1k", ["in", "out"]), part("C1", "1u", ["out", "0"])];
    let results = simulate("rc-step", &parts, ".tran 1u 5m 0 1u");
    let out = results.vector("v(/out)").unwrap();
    let times = &results.scale.values;
    for (at, t) in times.iter().enumerate().filter(|(_, t)| **t > 1e-5) {
        let exact = 1.0 - (-t / 1e-3).exp();
        assert!(
            (out.values[at] - exact).abs() < 2e-4,
            "{t} s: {}, not {exact}",
            out.values[at]
        );
    }
    let at = times.iter().position(|t| *t >= 1e-3).unwrap();
    let (t0, t1, v0, v1) = (times[at - 1], times[at], out.values[at - 1], out.values[at]);
    let at_rc = v0 + (v1 - v0) * (1e-3 - t0) / (t1 - t0);
    println!("RC step at t = RC: {at_rc}");
    assert!((at_rc - 0.632_120_6).abs() < 2e-4, "{at_rc}");
}

/// L = 1m and this C resonate at 1 kHz.
const RESONANT_C: f64 = 25.3303e-6;

#[test]
#[ignore = "needs ngspice"]
fn series_rlc_resonance() {
    let source = Part {
        fields: &[("Sim.Device", "V"), ("Sim.Type", "DC"), ("Sim.Params", "dc=0 ac=1")],
        ..part("V1", "", ["in", "0"])
    };
    let parts = [
        source,
        part("L1", "1m", ["in", "a"]),
        part("C1", "25.3303u", ["a", "out"]),
        part("R1", "10", ["out", "0"]),
    ];
    let ac = Analysis::Ac {
        scale: ecad_spice::Scale::Decade,
        points: "100".into(),
        start: "100".into(),
        stop: "10k".into(),
    };
    let results = simulate("rlc-ac", &parts, &ac.command().unwrap());
    let out = results.vector("v(/out)").unwrap();
    let frequencies = &results.scale.values;
    for (at, f) in frequencies.iter().enumerate() {
        // |V(R)| = R / √(R² + (ωL − 1/ωC)²)
        let w = 2.0 * PI * f;
        let exact = 10.0 / (100.0 + (w * 1e-3 - 1.0 / (w * RESONANT_C)).powi(2)).sqrt();
        assert!(
            (out.magnitude(at) - exact).abs() < 1e-9,
            "{f} Hz: {}, not {exact}",
            out.magnitude(at)
        );
    }
    let resonance = 1.0 / (2.0 * PI * (1e-3 * RESONANT_C).sqrt());
    let peak = (0..frequencies.len())
        .max_by(|a, b| out.magnitude(*a).total_cmp(&out.magnitude(*b)))
        .unwrap();
    assert!(
        (frequencies[peak] - 1000.0).abs() < 1e-6,
        "peak at {} Hz",
        frequencies[peak]
    );
    assert!((resonance - 1000.0).abs() < 0.01, "{resonance}");
    println!(
        "RLC peak at {} Hz of {resonance} Hz: {}",
        frequencies[peak],
        out.magnitude(peak)
    );
    assert!((out.magnitude(peak) - 1.0).abs() < 1e-6, "{}", out.magnitude(peak));
}

#[test]
fn signals_take_the_names_of_the_schematic() {
    let path = write(
        "names",
        &[part("V1", "10", ["In", "0"]), part("Rload1", "1k", ["In", "0"])],
        &[],
    );
    let netlist = netlist_of(&path);
    assert_eq!(netlist.signal("v(/in)"), "V(/In)");
    assert_eq!(netlist.signal("i(rload1)"), "I(Rload1)");
    assert_eq!(netlist.signal("v-sweep"), "v-sweep");
}

#[test]
#[ignore = "needs ngspice"]
fn a_long_run_stops_when_asked() {
    let parts = [
        part("V1", "PULSE(0 1 0 1n 1n 1u 2u)", ["in", "0"]),
        part("R1", "1k", ["in", "out"]),
        part("C1", "1n", ["out", "0"]),
    ];
    let path = write("stopped", &parts, &[]);
    let text = netlist_of(&path).text(Some(".tran 1p 1"));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopping = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        stopping.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let started = std::time::Instant::now();
    let ran = run::run(&text, &path.parent().unwrap().join("run"), &stop);
    assert_eq!(ran.err().as_deref(), Some(ecad_spice::STOPPED));
    assert!(started.elapsed().as_secs_f64() < 2., "took {:?}", started.elapsed());
}
