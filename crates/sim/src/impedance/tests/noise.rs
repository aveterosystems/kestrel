//! Crosstalk of a stretch of lines, worked out by modes, against a ladder of coupled inductors and capacitors in
//! ngspice (`crates/sim/tests/coupled_noise.py`), and the coefficients for weak coupling against both.

use crate::impedance::step_noise;

/// What `coupled_noise.py 2000` prints: capacitance in pF/m, inductance in nH/m, metres, rise time, and the peaks at
/// the near and far end of each line for a step on the first. The ladder's far ends come closer to ours as its pieces
/// and steps get finer: that of the offset tracks was -0.0565 with 1000 pieces and steps of a hundredth of the rise.
#[allow(clippy::type_complexity)]
const SPICE: [(&str, &[f64], &[f64], f64, f64, &[f64], &[f64]); 3] = [
    (
        "Delbare and De Zutter",
        &[
            142.09, -21.765, -0.8920, -21.765, 93.529, -18.098, -0.8920, -18.098, 87.962,
        ],
        &[277.7, 87.8, 36.8, 87.8, 328.6, 115.8, 36.8, 115.8, 338.0],
        0.1,
        100e-12,
        &[1.054898, 0.139302, 0.077116],
        &[1.000002, -0.274094, -0.221632],
    ),
    (
        "Broadside 1 mm",
        &[323.7592, -189.7480, -189.7480, 323.7591],
        &[209.3886, 122.7180, 122.7180, 209.3886],
        0.05,
        50e-12,
        &[1.000001, 0.320662],
        &[1.000001, 0.060513],
    ),
    (
        "Offset broadside",
        &[128.3432, -15.94163, -15.94163, 128.3436],
        &[383.5943, 52.78384, 52.78384, 383.5933],
        0.05,
        50e-12,
        &[1.005575, 0.065758],
        &[1.000003, -0.050013],
    ),
];

fn rows(cells: &[f64], scale: f64) -> Vec<Vec<f64>> {
    let n = (cells.len() as f64).sqrt().round() as usize;
    cells
        .chunks(n)
        .map(|row| row.iter().map(|v| v * scale).collect())
        .collect()
}

#[test]
fn coupled_lines_by_ngspice() {
    for (name, farads, henries, metres, rise, near, far) in SPICE {
        let noise = step_noise(&rows(farads, 1e-12), &rows(henries, 1e-9), 0, metres, rise).unwrap();
        // Measured: 0.26 % of the step at most, at the far end of the offset tracks.
        for i in 0..near.len() {
            for (end, ours, theirs) in [("near", noise.near[i], near[i]), ("far", noise.far[i], far[i])] {
                assert!(
                    (ours - theirs).abs() < 0.003,
                    "{name}, {end} end of {}: {ours} against {theirs}",
                    i + 1
                );
            }
        }
    }
}

/// Bogatin's coefficients, which hold for weak coupling, against the exact answer for a pair on the usual four layers:
/// the near end of a stretch long enough to saturate, and the far end of a short one, at gaps from wide to tight.
#[test]
fn weak_coupling_holds_until_the_lines_are_close() {
    use super::behaviour::four_layers;
    use crate::impedance::{Line, solve};
    let stack = four_layers();
    let um = |v: f64| ecad_model::mm(v * 1e-3);
    let (rise, long, short) = (50e-12, 0.1, 0.005);
    println!(
        "{:<12} {:>6} {:>10} {:>10} {:>10} {:>10}",
        "", "gap", "near weak", "exact", "far weak", "exact"
    );
    for (name, layer, planes) in [
        ("Microstrip", ecad_model::LayerId(0), vec![ecad_model::LayerId(1)]),
        (
            "Stripline",
            ecad_model::LayerId(1),
            vec![ecad_model::LayerId(0), ecad_model::LayerId(2)],
        ),
    ] {
        for gap in [400.0, 200.0, 100.0, 50.0] {
            let line = Line::pair(layer, um(120.0), um(gap), &planes);
            let answer = solve(&stack, &line.section()).unwrap();
            let weak = answer.crosstalk(1, 0).unwrap();
            let near = step_noise(&answer.capacitance, &answer.inductance, 0, long, rise)
                .unwrap()
                .near[1];
            let far = step_noise(&answer.capacitance, &answer.inductance, 0, short, rise)
                .unwrap()
                .far[1];
            let weak_far = weak.far * short / rise;
            println!(
                "{name:<12} {gap:>6} {:>10.5} {near:>10.5} {weak_far:>10.5} {far:>10.5}",
                weak.near
            );
            let off = (weak.near / near - 1.0).abs();
            // Within a tenth wherever the near end is under 5 %.
            if near.abs() < 0.05 {
                assert!(off < 0.1, "{name} {gap}: {} against {near}", weak.near);
            }
        }
    }
}
