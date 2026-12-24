//! What an edge meets, against waves that bounce at every change of a line without loss.

use ecad_model::Point;

use crate::impedance::{Stretch, met_by_edge};

/// Seconds that the waves take from one joint to the next.
const STEP: f64 = 0.25e-12;

/// Stretches in a row, from their ohms and picoseconds.
fn row(parts: &[(f64, f64)]) -> Vec<Stretch> {
    let at = |i: usize| Point::new(i as i64, 0);
    let stretch = |(i, &(ohms, delay)): (usize, &(f64, f64))| Stretch {
        ends: [at(i), at(i + 1)],
        delay: delay * 1e-12,
        ohms,
    };
    parts.iter().enumerate().map(stretch).collect()
}

/// What an instrument with this edge reads at the near end: the lowest and the highest of all it sees. At every
/// joint a wave splits by the two impedances there, which is the exact solution of a line without loss.
fn read(parts: &[(f64, f64)], matched: f64, edge: f64) -> [f64; 2] {
    let cells = parts
        .iter()
        .flat_map(|&(ohms, delay)| vec![ohms; (delay * 1e-12 / STEP).round() as usize]);
    let ohms: Vec<f64> = [matched].into_iter().chain(cells).chain([matched]).collect();
    let joints: Vec<f64> = ohms.windows(2).map(|z| (z[1] - z[0]) / (z[1] + z[0])).collect();
    let cells = joints.len() - 1;
    let (mut right, mut left) = (vec![0.; cells], vec![0.; cells]);
    let mut met = [matched; 2];
    for step in 0..(edge / STEP) as usize * 2 + 4 * cells {
        let sent = (step as f64 * STEP / edge).min(1.);
        let (was_right, was_left) = (right.clone(), left.clone());
        for (joint, share) in joints.iter().enumerate() {
            let going = if joint == 0 { sent } else { was_right[joint - 1] };
            let coming = was_left.get(joint).copied().unwrap_or(0.);
            if joint < cells {
                right[joint] = (1. + share) * going - share * coming;
            }
            let back = share * going + (1. - share) * coming;
            if joint > 0 {
                left[joint - 1] = back;
            } else {
                let reads = matched * (1. + back) / (1. - back);
                met = [met[0].min(reads), met[1].max(reads)];
            }
        }
    }
    met
}

#[test]
fn an_edge_meets_what_the_waves_send_back() {
    let lines: [&[(f64, f64)]; 6] = [
        &[(90., 100.), (170., 5.), (90., 100.)],
        &[(90., 100.), (170., 5.), (90., 25.), (170., 5.), (90., 100.)],
        &[(90., 100.), (113., 40.), (90., 100.)],
        &[(90., 60.), (70., 15.), (120., 15.), (90., 60.)],
        &[(105., 100.)],
        &[(100., 200.), (170., 5.), (100., 60.), (170., 5.), (100., 200.)],
    ];
    let mut worst = 0_f64;
    for parts in lines {
        for edge in [50e-12, 100e-12, 300e-12] {
            // Beyond the ends the edge meets 90 ohms, which the instrument always reads at first.
            let ours = met_by_edge(&row(parts), 90., edge).unwrap();
            let ours = [ours[0].min(90.), ours[1].max(90.)];
            let truth = read(parts, 90., edge);
            println!("{edge:.0e} s: {ours:.1?} for {truth:.1?}");
            worst = worst.max((ours[0] / truth[0] - 1.).abs());
            worst = worst.max((ours[1] / truth[1] - 1.).abs());
        }
    }
    // The rule leaves out what is sent back twice, which is about the square of what is sent back once.
    assert!(worst < 0.01, "{worst}");
}

#[test]
fn every_way_down_a_line_with_branches_counts() {
    // A quarter of the window is high, on a branch in the middle and at one end of a ring.
    let mut line = row(&[(50., 100.), (50., 100.)]);
    let at = |x, y| Point::new(x, y);
    let more = |ends, delay: f64, ohms| Stretch {
        ends,
        delay: delay * 1e-12,
        ohms,
    };
    let even = met_by_edge(&line, 50., 40e-12).unwrap();
    assert!(even.iter().all(|z| (z - 50.).abs() < 1e-9), "{even:?}");
    line.push(more([at(1, 0), at(1, 1)], 5., 100.));
    let [low, high] = met_by_edge(&line, 50., 40e-12).unwrap();
    // 15 ps of 50 ohms and 5 of 100: the root of 1250 over 0.35.
    assert!((low - 50.).abs() < 1e-9 && (high - (1250_f64 / 0.35).sqrt()).abs() < 1e-9);
    line.push(more([at(1, 1), at(0, 0)], 1., 50.));
    assert!(met_by_edge(&line, 50., 40e-12).is_some());
    assert_eq!(met_by_edge(&[], 50., 40e-12), None);
}
