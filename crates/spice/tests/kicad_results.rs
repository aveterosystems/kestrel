//! ngspice's answers for KiCad's simulation demos: run on our netlist, and on the one `kicad-cli`
//! writes, they must agree to solver precision.

mod common;

use common::{corpus_schematics, kicad_netlist, netlist_of};
use ecad_spice::run::run;

/// Those left out, and why.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "rlc",
        "kicad-cli 10.0.0 writes a pulse without a period, which ngspice 46 repeats",
    ),
    (
        "switches",
        "kicad-cli 10.0.0 writes a pulse without a period, which ngspice 46 repeats",
    ),
    ("q17", "kicad-cli 10.0.0 leaves models out"),
    ("hv_converter", "takes four minutes"),
    ("v_i_sources", "its random sources draw other numbers on every run"),
    ("ibis", "IBIS models aren't read"),
    ("legacy_laser_driver", "KiCad 6 Spice_* fields aren't read"),
    ("legacy_pot", "KiCad 6 Spice_* fields aren't read"),
    ("legacy_rectifier", "KiCad 6 Spice_* fields aren't read"),
    ("legacy_sallen_key", "KiCad 6 Spice_* fields aren't read"),
    ("legacy_sources", "KiCad 6 Spice_* fields aren't read"),
];

#[test]
#[ignore = "needs KiCad's demos from scripts/corpus.sh, kicad-cli and ngspice"]
fn results_are_as_on_kicads_netlist() {
    let scratch = std::env::temp_dir().join(format!("ecad-spice-results-{}", std::process::id()));
    let mut failed = vec![];
    for path in corpus_schematics() {
        let name = path
            .parent()
            .and_then(|p| p.file_name())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if LEFT_OUT.iter().any(|(left, _)| *left == name) {
            continue;
        }
        let netlist = netlist_of(&path);
        if netlist.sheet_analysis().is_none() {
            println!("{name}: no analysis on the sheet");
            continue;
        }
        let Some(theirs) = kicad_netlist(&path) else { continue };
        let started = std::time::Instant::now();
        // ngspice's answer depends a little on the order of the lines, through the order of its
        // matrix, so ours are put in KiCad's order.
        let ours = in_order_of(&netlist.text(None), &theirs);
        let ours = run(&ours, &scratch.join(format!("{name}-ours")), &Default::default());
        let theirs = run(&theirs, &scratch.join(format!("{name}-kicad")), &Default::default());
        let (ours, theirs) = match (ours, theirs) {
            (Ok(ours), Ok(theirs)) => (ours, theirs),
            (ours, theirs) => {
                println!(
                    "{name}: ours {:?}, KiCad's {:?}",
                    ours.as_ref().err(),
                    theirs.as_ref().err()
                );
                if ours.is_err() != theirs.is_err() {
                    failed.push(name);
                }
                continue;
            }
        };
        let same_points = ours.scale.values == theirs.scale.values;
        let (mut worst, mut squares, mut count) = (0.0f64, 0.0f64, 0usize);
        let mut missing = ours.vectors.len() != theirs.vectors.len();
        for vector in &theirs.vectors {
            let Some(mine) = ours.vector(&vector.name) else {
                missing = true;
                continue;
            };
            let size = vector.values.iter().fold(1e-12f64, |m, v| m.max(v.abs()));
            for (at, x) in theirs.scale.values.iter().enumerate() {
                let difference = if same_points {
                    (vector.values[at] - mine.values[at]).hypot(part(&vector.imaginary, at) - part(&mine.imaginary, at))
                } else {
                    (vector.values[at] - between(&ours.scale.values, &mine.values, *x)).abs()
                };
                worst = worst.max(difference / size);
                squares += (difference / size).powi(2);
                count += 1;
            }
        }
        let rms = (squares / count.max(1) as f64).sqrt();
        let seconds = started.elapsed().as_secs_f64();
        let points = if same_points {
            "the same points".to_owned()
        } else {
            format!("{} and {} points", theirs.scale.values.len(), ours.scale.values.len())
        };
        println!(
            "{name}: {} vectors at {points}, of full scale worst {worst:.1e}, RMS {rms:.1e}, {seconds:.1} s",
            ours.vectors.len()
        );
        // On the same points the answers are the same to solver precision. Otherwise ngspice chose
        // other time steps, and its error is bounded by its tolerance, reltol = 1e-3.
        let allowed = if same_points { 1e-9 } else { 1e-3 };
        if missing || rms > allowed {
            failed.push(name);
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(failed.is_empty(), "differ: {failed:?}");
}

/// The netlist with its parts in the order `other` has them.
fn in_order_of(netlist: &str, other: &str) -> String {
    let first = |line: &str| line.split_whitespace().next().unwrap_or_default().to_lowercase();
    let order: Vec<String> = other.lines().map(first).collect();
    let mut lines: Vec<&str> = netlist.lines().collect();
    let parts = lines
        .iter()
        .position(|l| l.starts_with(char::is_alphabetic))
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|l| l.starts_with(char::is_alphabetic))
        .map_or(parts, |e| e + 1);
    lines[parts..end].sort_by_key(|l| order.iter().position(|o| *o == first(l)));
    lines.join("\n") + "\n"
}

fn part(values: &[f64], at: usize) -> f64 {
    values.get(at).copied().unwrap_or(0.0)
}

/// The value at `x`, straight between the points on each side of it.
fn between(scale: &[f64], values: &[f64], x: f64) -> f64 {
    let after = scale.partition_point(|s| *s < x).clamp(1, scale.len() - 1);
    let (x0, x1, y0, y1) = (scale[after - 1], scale[after], values[after - 1], values[after]);
    if x1 == x0 {
        y1
    } else {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}
