//! What a net or a pin gives in a plot, against circuits whose answers are known exactly and against Kirchhoff's
//! current law on KiCad's own schematics.

mod common;

use std::f64::consts::PI;
use std::path::Path;

use common::sheet::{Part, write, write_used_twice};
use common::{corpus_schematics, netlist_of};
use ecad_spice::{Netlist, Results, Vector, run};

fn part<'a>(reference: &'a str, value: &'a str, nets: [&'a str; 2]) -> Part<'a> {
    Part {
        reference,
        value,
        nets,
        fields: &[],
    }
}

fn simulate(netlist: &Netlist, path: &Path, command: &str) -> Results {
    let text = netlist.text(Some(command));
    run::run(&text, &path.parent().unwrap().join("run"), &Default::default()).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// What ngspice found for a signal, by the name a plot gives it.
fn found<'a>(netlist: &Netlist, results: &'a Results, signal: &str) -> Option<&'a Vector> {
    results.vectors.iter().find(|v| netlist.signal(&v.name) == signal)
}

fn divider() -> [Part<'static>; 4] {
    [
        part("V1", "10", ["in", "0"]),
        part("R1", "1k", ["in", "Out"]),
        part("R2", "3k", ["Out", "0"]),
        part("L1", "1m", ["in", "coil"]),
    ]
}

/// The same sheet twice, a divider of 1k and 3k, on 10 V as A and on 20 V as B.
fn used_twice(name: &str) -> std::path::PathBuf {
    write_used_twice(
        name,
        &[part("V1", "10", ["a", "0"]), part("V2", "20", ["b", "0"])],
        &[
            (part("R1", "1k", ["in", "out"]), ["R1", "R3"]),
            (part("R2", "3k", ["out", "0"]), ["R2", "R4"]),
        ],
    )
}

#[test]
fn nets_and_pins_have_the_names_of_the_plot() {
    let netlist = netlist_of(&write("signal-names", &divider(), &["Rx /in /only_here 1k"]));
    assert_eq!(netlist.voltage_of("/Out").unwrap(), "V(/Out)");
    for pin in ["1", "2"] {
        let current = netlist.current_into("R1", pin).unwrap();
        assert_eq!((&*current.signal, &*current.into), ("I(R1)", "1"));
    }
    assert_eq!(netlist.pin_of("I(R1)"), Some(("R1", "1")));
    assert_eq!(netlist.pin_of("V(/Out)"), None);
}

#[test]
fn what_has_no_signal_says_why() {
    let left_out = Part {
        fields: &[("Sim.Enable", "0")],
        ..part("R9", "1k", ["in", "alone"])
    };
    let [v1, r1, r2, _] = divider();
    let netlist = netlist_of(&write("signal-refusals", &[v1, r1, r2, left_out], &[]));
    let ground = "Ground is 0 V. Every voltage is measured from it.";
    for net in ["0", "/0", "GND", "/GND"] {
        assert_eq!(netlist.voltage_of(net).unwrap_err(), ground);
    }
    assert_eq!(
        netlist.voltage_of("/alone").unwrap_err(),
        "No simulated part is on this net."
    );
    let refused = |part, pin| netlist.current_into(part, pin).unwrap_err();
    assert_eq!(refused("R9", "1"), "R9 is excluded from simulation.");
    assert_eq!(refused("R1", "7"), "Pin 7 of R1 isn't in its simulation model.");
}

#[test]
fn nodes_inside_a_model_are_not_on_the_schematic() {
    let netlist = netlist_of(&write("signal-inside", &[part("R1", "1k", ["+3.3V", "0"])], &[]));
    assert!(netlist.is_on_schematic("v(/+3.3v)"), "a net may have a dot in its name");
    assert!(netlist.is_on_schematic("i(r1)") && netlist.is_on_schematic("onoise_spectrum"));
    for inside in ["v(xu1.4)", "v(q1#collCI)", "i(xu1.r1)"] {
        assert!(!netlist.is_on_schematic(inside), "{inside}");
    }
}

#[test]
fn a_sheet_used_twice_has_signals_of_its_own_in_each_place() {
    let netlist = netlist_of(&used_twice("signals-twice"));
    assert_eq!(netlist.voltage_of("/A/out").unwrap(), "V(/A/out)");
    assert_eq!(netlist.voltage_of("/B/out").unwrap(), "V(/B/out)");
    assert_eq!(netlist.current_into("R3", "1").unwrap().signal, "I(R3)");
}

#[test]
#[ignore = "needs ngspice"]
fn a_divider_gives_its_exact_voltage_and_currents() {
    let path = write("signals-divider", &divider(), &[]);
    let netlist = netlist_of(&path);
    let results = simulate(&netlist, &path, ".op");
    let read = |signal: &str| found(&netlist, &results, signal).expect(signal).values[0];
    let current = |part| read(&netlist.current_into(part, "1").unwrap().signal);
    let out = read(&netlist.voltage_of("/Out").unwrap());
    // 10 V over 4k. It leaves the source by its first pin, so there it is negative.
    println!(
        "{out} V, R1 {} A, R2 {} A, V1 {} A",
        current("R1"),
        current("R2"),
        current("V1")
    );
    assert!((out - 7.5).abs() < 1e-9);
    assert!((current("R1") - 2.5e-3).abs() < 1e-12);
    assert!((current("R2") - 2.5e-3).abs() < 1e-12);
    assert!((current("V1") + 2.5e-3).abs() < 1e-12);
}

#[test]
#[ignore = "needs ngspice"]
fn each_use_of_a_sheet_gives_its_own_answer() {
    let path = used_twice("signals-twice-run");
    let netlist = netlist_of(&path);
    let results = simulate(&netlist, &path, ".op");
    let read = |signal: &str| found(&netlist, &results, signal).expect(signal).values[0];
    for (sheet, part, volts, amps) in [("A", "R1", 7.5, 2.5e-3), ("B", "R3", 15., 5e-3)] {
        let out = read(&netlist.voltage_of(&format!("/{sheet}/out")).unwrap());
        let current = read(&netlist.current_into(part, "1").unwrap().signal);
        println!("{sheet}: {out} V, {current} A");
        assert!((out - volts).abs() < 1e-9 && (current - amps).abs() < 1e-12);
    }
}

/// The current of an RC low-pass, 1k and 1 µF: e^(-t/RC)/R after a step, and 1/(R + 1/jωC) against frequency.
#[test]
#[ignore = "needs ngspice"]
fn an_rc_gives_its_exact_current_against_time_and_frequency() {
    let with = |fields| Part {
        fields,
        ..part("V1", "", ["in", "0"])
    };
    let rc = |source| [source, part("R1", "1k", ["in", "out"]), part("C1", "1u", ["out", "0"])];
    let step = with(&[
        ("Sim.Device", "V"),
        ("Sim.Type", "PULSE"),
        ("Sim.Params", "y1=0 y2=1 td=0 tr=1n tf=1n tw=1 per=2"),
    ]);
    let path = write("signals-step", &rc(step), &[]);
    let netlist = netlist_of(&path);
    let results = simulate(&netlist, &path, ".tran 1u 5m 0 1u");
    let mut worst = 0f64;
    for part in ["R1", "C1"] {
        let signal = netlist.current_into(part, "1").unwrap().signal;
        let current = found(&netlist, &results, &signal).unwrap();
        let points = results
            .scale
            .values
            .iter()
            .zip(&current.values)
            .filter(|(t, _)| **t > 1e-5);
        worst = points.fold(worst, |w, (t, i)| w.max((i - 1e-3 * (-t / 1e-3).exp()).abs()));
    }
    println!("step: worst {worst} A of 1 mA");
    assert!(worst < 2e-7, "{worst}");

    let ac = with(&[("Sim.Device", "V"), ("Sim.Type", "DC"), ("Sim.Params", "dc=0 ac=1")]);
    let path = write("signals-ac", &rc(ac), &[]);
    let netlist = netlist_of(&path);
    let results = simulate(&netlist, &path, ".ac dec 10 1 100k");
    let signal = netlist.current_into("C1", "1").unwrap().signal;
    let current = found(&netlist, &results, &signal).unwrap();
    let mut worst = 0f64;
    for (at, f) in results.scale.values.iter().enumerate() {
        let x = 1. / (2. * PI * f * 1e-6);
        let size = 1e6 + x * x;
        worst = worst.max((current.values[at] - 1e3 / size).abs() + (current.imaginary[at] - x / size).abs());
    }
    println!("AC: worst {worst} A of 1 mA");
    assert!(worst < 1e-12, "{worst}");
}

/// On every net of KiCad's schematics, the currents into the pins on it add up to nothing, whatever the parts are. A
/// current with the wrong sign or of another pin would show. Two pins of one part have opposite currents.
#[test]
#[ignore = "needs ngspice and the corpus"]
fn currents_into_the_pins_of_each_net_add_up_to_nothing() {
    let (mut nets_checked, mut worst, mut letters) = (0, 0f64, std::collections::BTreeSet::new());
    for path in corpus_schematics() {
        let netlist = netlist_of(&path);
        if !netlist.is_ready() || netlist.elements.is_empty() {
            continue;
        }
        let folder = std::env::temp_dir().join(format!("ecad-spice-kirchhoff-{}", std::process::id()));
        let Ok(results) = run::run(&netlist.text(Some(".op")), &folder, &Default::default()) else {
            println!("{}: ngspice finds no operating point", path.display());
            continue;
        };
        let into = |reference: &str, pin: &str| -> Option<f64> {
            let current = netlist.current_into(reference, pin).ok()?;
            let vector = found(&netlist, &results, &current.signal);
            let vector = vector.unwrap_or_else(|| panic!("{}: no {}", path.display(), current.signal));
            Some(if current.into == pin {
                vector.values[0]
            } else {
                -vector.values[0]
            })
        };
        let mut nets: std::collections::BTreeMap<&str, Vec<(&str, Option<f64>)>> = Default::default();
        for part in netlist.elements.iter().filter(|e| e.model.enabled) {
            for (pin, net) in part.pin_numbers.iter().zip(&part.nets) {
                let is_modelled = part.model.pins.iter().any(|p| p.symbol_pin == *pin);
                if is_modelled || part.model.raw.is_some() {
                    letters.insert(part.name().remove(0));
                    nets.entry(net)
                        .or_default()
                        .push((&part.reference, into(&part.reference, pin)));
                }
            }
        }
        // Ground also has nodes inside models on it, and SPICE on the sheet may join any net.
        let has_parts_as_text = netlist.directives.iter().any(|d| !d.trim_start().starts_with('.'));
        for (net, pins) in nets
            .iter()
            .filter(|(net, _)| !has_parts_as_text && !["0", "GND"].contains(net))
        {
            let Some(currents) = pins.iter().map(|p| p.1).collect::<Option<Vec<f64>>>() else {
                continue;
            };
            let sum: f64 = currents.iter().sum();
            let largest = currents.iter().fold(0f64, |m, c| m.max(c.abs()));
            assert!(
                sum.abs() < 1e-9 + 1e-6 * largest,
                "{}: {net} {sum} {pins:?}",
                path.display()
            );
            nets_checked += 1;
            worst = worst.max(sum.abs());
        }
    }
    println!("{nets_checked} nets, worst {worst} A, parts {letters:?}");
    assert!(nets_checked > 100);
}
