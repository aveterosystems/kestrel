//! A driver and a receiver of IBIS models joined by a line, against the same in ngspice through KiCad's own
//! translation of the models to SPICE (kibis.cpp). `ECAD_KIBIS` names a folder with one folder for each case, which
//! holds the IBIS file as `part.ibs` and what `kicad-cli sch export netlist --format spice` made of its driver, as
//! `U4.cache`, and of its receiver, as `U6.cache`.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

use super::run::run_with;
use super::*;
use crate::ibis::{Buffer, Corner, Die, Switching, read};

/// A pin and its model.
type Pin = (&'static str, &'static str);

/// Each case: its folder, component, and the pins of its driver and its receiver with their models.
const CASES: [(&str, &str, [Pin; 2]); 5] = [
    ("max31865", "MAX31865ATP", [("14", "DOUT"), ("11", "SCLK")]),
    ("pic16f18324", "pic16f18324", [("2", "io_dig"), ("4", "in_nmclr")]),
    (
        "lvc1g04",
        "LVC1G04_DCK",
        [("4", "LVC1G04_OUT_33"), ("2", "LVC1G04_IN_33")],
    ),
    ("w25q128", "W25Q128JVSIQ", [("2", "DO"), ("5", "DI")]),
    ("cdclvc1102", "cdclvc1102", [("3", "H_out_3p3"), ("1", "H_in_3p3")]),
];
/// Lines as ohms, seconds and ohms in series from end to end.
const LINES: [(f64, f64, f64); 3] = [(50.0, 1e-9, 0.0), (75.0, 0.3e-9, 0.0), (40.0, 2e-9, 5.0)];
const STEP: f64 = 1e-12;
const UNTIL: f64 = 25e-9;
/// docs/SIGNALS.md, step 8: within 1 % of the swing.
const WITHIN: f64 = 0.01;
/// Cases where kibis itself is further from the file. Into 50 Ω to ground, kibis's LVC1G04_OUT_33 is 1.17 % of the
/// swing from the file's own rising waveform, and ours 0.08 %.
const KIBIS_OFF: [(&str, f64); 1] = [("lvc1g04", 0.02)];

fn folder(case: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("ECAD_KIBIS").expect("ECAD_KIBIS names the folder of cases")).join(case)
}

/// The volts at the driver's pin and at the receiver's, by ngspice, from the moment the driver begins to switch.
fn spice(case: &str, component: &str, (ohms, delay, resistance): (f64, f64, f64)) -> Vec<(f64, [f64; 2])> {
    let at = folder(case);
    let line = if resistance > 0.0 {
        // Per metre over a length of one: L and C from the impedance and the delay.
        format!(
            "O1 drv 0 rcv 0 lossy\n.model lossy ltra r={resistance} l={} g=0 c={} len=1",
            ohms * delay,
            delay / ohms
        )
    } else {
        format!("T1 drv 0 rcv 0 Z0={ohms} TD={delay}")
    };
    let out = std::env::temp_dir().join(format!("kibis_{case}_{}.txt", std::process::id()));
    let deck = format!(
        "kibis\n.include {driver}\n.include {receiver}\nXD 0 drv U4.{component}\n{line}\nXR 0 rcv U6.{component}\n\
         .tran 0.5p {UNTIL}\n.control\nrun\nwrdata {out} v(drv) v(rcv)\n.endc\n.end\n",
        driver = at.join("U4.cache").display(),
        receiver = at.join("U6.cache").display(),
        out = out.display(),
    );
    let file = out.with_extension("cir");
    std::fs::write(&file, deck).unwrap();
    let run = Command::new("ngspice")
        .arg("-b")
        .arg(&file)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = std::fs::read_to_string(&out).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&run.stdout)));
    let _ = (std::fs::remove_file(&file), std::fs::remove_file(&out));
    let row = |line: &str| {
        let cells: Vec<f64> = line.split_whitespace().filter_map(|c| c.parse().ok()).collect();
        (cells.len() >= 4).then(|| (cells[0], [cells[1], cells[3]]))
    };
    text.lines().filter_map(row).collect()
}

/// The same by ours: volts at the driver's pin and at the receiver's, from the first step on, with when that is.
fn ours(case: &str, component: &str, pins: [Pin; 2], line: (f64, f64, f64)) -> (f64, Vec<[f32; 2]>) {
    let (ibis, _) = read(&std::fs::read(folder(case).join("part.ibs")).unwrap()).unwrap();
    let component = ibis.components.iter().find(|c| c.name == component).unwrap();
    let die = |(pin, model): Pin, drives: bool| {
        let model = ibis.model(model).unwrap();
        let buffer = Buffer::new(model, Corner::Typical);
        let switching = drives
            .then(|| Switching::new(model, &buffer, Corner::Typical, true))
            .flatten();
        let package = component.package_of(component.pin(pin).unwrap(), Corner::Typical);
        Die::new(buffer, switching, package, STEP)
    };
    let (ohms, delay, resistance) = line;
    let network = Network {
        places: 2,
        lines: vec![Line {
            ends: [0, 1],
            parts: vec![Part {
                delay,
                ohms,
                resistance,
            }],
        }],
        driver: Driver {
            place: 0,
            ohms,
            edge: Edge::from_10_to_90(1e-9),
        },
        loads: vec![],
        dies: vec![(0, die(pins[0], true)), (1, die(pins[1], false))],
    };
    let run = run_with(&network, &[0, 1], STEP, &AtomicBool::new(false)).unwrap();
    let volts = run.fine[0].iter().zip(&run.fine[1]).map(|(a, b)| [*a, *b]).collect();
    (run.first, volts)
}

#[test]
#[ignore = "needs ngspice and the cases of ECAD_KIBIS"]
fn a_channel_of_ibis_models_rings_as_kibis_in_ngspice() {
    let mut failed = vec![];
    for (case, component, pins) in CASES {
        let within = KIBIS_OFF
            .iter()
            .find(|(name, _)| *name == case)
            .map_or(WITHIN, |(_, off)| *off);
        for line in LINES {
            let theirs = spice(case, component, line);
            let (first, volts) = ours(case, component, pins, line);
            let mut most = [0.0f64; 2];
            for place in 0..2 {
                let all = theirs.iter().map(|(_, v)| v[place]);
                let swing = all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min);
                for (n, ours) in volts.iter().enumerate() {
                    let seconds = first + STEP * n as f64;
                    if !(0.0..UNTIL).contains(&seconds) {
                        continue;
                    }
                    let at = theirs.partition_point(|(t, _)| *t < seconds).clamp(1, theirs.len() - 1);
                    let ((t0, v0), (t1, v1)) = (theirs[at - 1], theirs[at]);
                    let share = ((seconds - t0) / (t1 - t0)).clamp(0.0, 1.0);
                    let wanted = v0[place] + (v1[place] - v0[place]) * share;
                    most[place] = most[place].max((f64::from(ours[place]) - wanted).abs() / swing);
                }
            }
            println!(
                "{case}, {line:?}: driver {:.3} %, receiver {:.3} %",
                most[0] * 100.0,
                most[1] * 100.0
            );
            if most[0].max(most[1]) > within {
                failed.push(format!("{case}, {line:?}: {most:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
