//! Edges on lines whose answer is known exactly: every echo written down by hand, or a closed form.

use std::sync::atomic::AtomicBool;

use super::run::{FINE, run_with};
use super::*;

const EDGE: Edge = Edge::from_10_to_90(100e-12);
/// No whole number of steps, so that rounding to them shows.
const LONG: f64 = 437.3e-12;
/// The largest difference allowed, as a share of the driver's step.
const OFF: f64 = 1e-4;

fn part(delay: f64, ohms: f64) -> Part {
    Part {
        delay,
        ohms,
        resistance: 0.0,
    }
}

fn line(from: usize, to: usize, parts: &[Part]) -> Line {
    Line {
        ends: [from, to],
        parts: parts.to_vec(),
    }
}

/// Driven at the first place, with the lines given and the loads at some places.
fn network(ohms: f64, lines: Vec<Line>, loads: &[(usize, Option<f64>, f64)]) -> Network {
    let load = |&(place, ohms, farads): &(usize, Option<f64>, f64)| Load { place, ohms, farads };
    Network {
        places: lines.iter().flat_map(|l| l.ends).max().unwrap() + 1,
        lines,
        driver: Driver {
            place: 0,
            ohms,
            edge: EDGE,
        },
        loads: loads.iter().map(load).collect(),
        dies: vec![],
    }
}

/// How far the voltage at a place ever is from what it should be, as a share of the driver's step.
fn furthest(network: &Network, place: usize, fine: f64, wanted: &dyn Fn(f64) -> f64) -> f64 {
    let step = EDGE.long_rise() / fine;
    let run = run_with(network, &[place], step, &AtomicBool::new(false)).unwrap();
    assert!(run.quiet && run.traces[0].len() > 20);
    let off = |(i, volts): (usize, &f32)| {
        let seconds = run.first + run.every * i as f64;
        (f64::from(*volts) * run.level - wanted(seconds)).abs()
    };
    run.traces[0].iter().enumerate().map(off).fold(0.0, f64::max)
}

/// Checks a place against its exact answer, and that half the step gives the same.
fn check(name: &str, network: &Network, place: usize, wanted: impl Fn(f64) -> f64) {
    let [usual, fine] = [FINE, 2.0 * FINE].map(|fine| furthest(network, place, fine, &wanted));
    println!(
        "{name}: {:.4} %, with half the step {:.4} %",
        usual * 100.0,
        fine * 100.0
    );
    assert!(usual < OFF && fine < OFF, "{name}: {usual} {fine}");
}

fn edge(seconds: f64) -> f64 {
    EDGE.height(seconds)
}

/// Echoes on one line: what sets out, what the far end and the near end send back.
fn bounces(seconds: f64, out: f64, far: f64, near: f64, at_far: bool) -> f64 {
    let echo = |k: i32| {
        let round = 2.0 * LONG * f64::from(k);
        let size = out * (far * near).powi(k);
        if at_far {
            size * (1.0 + far) * edge(seconds - LONG - round)
        } else {
            size * (edge(seconds - round) + far * edge(seconds - round - 2.0 * LONG))
        }
    };
    (0..200).map(echo).sum()
}

fn mirror(end: f64, line: f64) -> f64 {
    (end - line) / (end + line)
}

#[test]
fn a_matched_line_only_delays_the_edge() {
    let net = network(50.0, vec![line(0, 1, &[part(LONG, 50.0)])], &[(1, Some(50.0), 0.0)]);
    check("matched, far end", &net, 1, |t| edge(t - LONG) / 2.0);
    check("matched, near end", &net, 0, |t| edge(t) / 2.0);
    let run = run(&net, &[1], &AtomicBool::new(false)).unwrap();
    let Reading {
        overshoot,
        undershoot,
        delay,
        settled,
    } = run.readings[0];
    assert!(overshoot < 1e-6 && undershoot < 1e-6 && (run.level - 0.5).abs() < 1e-12);
    assert!((delay.unwrap() - LONG).abs() < 0.01e-12);
    // 90 % is half of the rise from 10 to 90 % after the middle.
    assert!((settled - LONG - 50e-12).abs() < 0.01e-12, "{settled:e}");
}

#[test]
fn open_and_shorted_ends_send_the_edge_back_and_forth() {
    for driver in [10.0, 25.0, 120.0] {
        let out = 60.0 / (60.0 + driver);
        for (name, load, far) in [("open", None, 1.0), ("shorted", Some(1e-9), -1.0)] {
            let net = network(driver, vec![line(0, 1, &[part(LONG, 60.0)])], &[(1, load, 0.0)]);
            for place in [0, 1] {
                let wanted = |t| bounces(t, out, far, mirror(driver, 60.0), place == 1);
                // A shorted end comes to rest at nothing, which no share can be taken of.
                if load.is_some() {
                    let run = run_with(&net, &[place], EDGE.long_rise() / FINE, &AtomicBool::new(false)).unwrap();
                    let off =
                        |(i, v): (usize, &f32)| f64::from(*v) * run.level - wanted(run.first + run.every * i as f64);
                    let most = run.traces[0]
                        .iter()
                        .enumerate()
                        .map(off)
                        .fold(0.0, |a: f64, b| a.max(b.abs()));
                    println!("{name} behind {driver} Ω at {place}: {:.4} %", most * 100.0);
                    assert!(most < OFF, "{most}");
                } else {
                    check(&format!("{name} behind {driver} Ω at {place}"), &net, place, wanted);
                }
            }
        }
    }
}

#[test]
fn an_open_end_overshoots_and_falls_back_as_the_first_echoes_say() {
    // An edge that is over long before its echo comes back shows each of them in full.
    let long = 2e-9;
    let net = network(20.0, vec![line(0, 1, &[part(long, 60.0)])], &[]);
    let reading = run(&net, &[1], &AtomicBool::new(false)).unwrap().readings[0];
    let near = mirror(20.0, 60.0);
    assert!((reading.overshoot - (1.5 - 1.0)).abs() < 1e-4, "{reading:?}");
    assert!((reading.undershoot - (1.0 - 1.5 * (1.0 + near))).abs() < 1e-4);
    // It stands at 1½, ¾, 1⅛ and ¹⁵⁄₁₆ in turn. On the way to the last it comes past 1.1 for good.
    let height = edge(reading.settled - 7.0 * long);
    assert!((height - 0.025 / 0.1875).abs() < 1e-3, "{reading:?}");
}

#[test]
fn a_change_of_impedance_sends_back_its_share() {
    let parts = [part(LONG, 50.0), part(200e-12, 75.0)];
    let share = mirror(75.0, 50.0);
    // As parts of one line, and as two lines that meet.
    let one = vec![line(0, 1, &parts)];
    let two = vec![line(0, 2, &parts[..1]), line(1, 2, &[parts[1]])];
    for (name, lines) in [("one line", one), ("two lines", two)] {
        let net = network(50.0, lines, &[(1, Some(75.0), 0.0)]);
        check(&format!("step, near end, {name}"), &net, 0, |t| {
            (edge(t) + share * edge(t - 2.0 * LONG)) / 2.0
        });
        check(&format!("step, far end, {name}"), &net, 1, |t| {
            (1.0 + share) * edge(t - LONG - 200e-12) / 2.0
        });
    }
}

#[test]
fn a_stub_and_a_junction_of_three_share_the_edge() {
    let stub = 160.7e-12;
    let lines = vec![
        line(0, 1, &[part(LONG, 50.0)]),
        line(1, 2, &[part(LONG, 50.0)]),
        line(1, 3, &[part(stub, 50.0)]),
    ];
    // Two thirds go on at the junction, and a third comes back upside down.
    let net = network(50.0, lines.clone(), &[(2, Some(50.0), 0.0)]);
    check("open stub", &net, 2, |t| {
        let echo = |k: i32| 4.0 / 9.0 * (-1.0_f64 / 3.0).powi(k - 1) * edge(t - 2.0 * LONG - 2.0 * stub * f64::from(k));
        (2.0 / 3.0 * edge(t - 2.0 * LONG) + (1..60).map(echo).sum::<f64>()) / 2.0
    });
    let mut unlike = lines;
    (unlike[1].parts[0].ohms, unlike[2].parts[0].ohms) = (75.0, 90.0);
    let net = network(50.0, unlike, &[(2, Some(75.0), 0.0), (3, Some(90.0), 0.0)]);
    let both = 1.0 / (1.0 / 75.0 + 1.0 / 90.0);
    let share = mirror(both, 50.0);
    check("three lines, near end", &net, 0, |t| {
        (edge(t) + share * edge(t - 2.0 * LONG)) / 2.0
    });
    check("three lines, second", &net, 2, |t| {
        (1.0 + share) * edge(t - 2.0 * LONG) / 2.0
    });
    check("three lines, third", &net, 3, |t| {
        (1.0 + share) * edge(t - LONG - stub) / 2.0
    });
}

/// An edge through a resistor into a capacitor: the bell curve of its slope, held up by an exponential.
fn charged(seconds: f64, time: f64) -> f64 {
    let sigma = EDGE.long_rise() / 2.563_103;
    edge(seconds) - (sigma * sigma / (2.0 * time * time) - seconds / time).exp() * edge(seconds - sigma * sigma / time)
}

#[test]
fn a_capacitor_at_the_end_charges_through_the_line() {
    for (ohms, farads) in [(None, 5e-12), (None, 0.5e-12), (Some(100.0), 5e-12)] {
        let net = network(50.0, vec![line(0, 1, &[part(LONG, 50.0)])], &[(1, ohms, farads)]);
        let level = ohms.map_or(1.0, |r| r / (r + 50.0));
        let time = 50.0 * level * farads;
        let late = |t: f64| level * charged(t - LONG, time);
        check(&format!("{ohms:?} and {farads:e} F, far end"), &net, 1, late);
        // What comes back is all there is less what set out.
        check(&format!("{ohms:?} and {farads:e} F, near end"), &net, 0, |t| {
            edge(t) / 2.0 + late(t - LONG) - edge(t - 2.0 * LONG) / 2.0
        });
    }
}

#[test]
fn a_loop_brings_two_edges_to_its_far_side() {
    let (short, long) = (150.2e-12, 390.9e-12);
    let lines = vec![
        line(0, 1, &[part(LONG, 50.0)]),
        line(1, 2, &[part(short, 100.0)]),
        line(2, 1, &[part(long, 100.0)]),
        line(2, 3, &[part(LONG, 50.0)]),
    ];
    let run = run(
        &network(50.0, lines, &[(3, Some(50.0), 0.0)]),
        &[3],
        &AtomicBool::new(false),
    )
    .unwrap();
    // The two halves together fit the line, so before any echo each brings half: the first to come meets 50 and 100
    // ohms side by side on the other side, and passes on 2·33.3/133.3 of itself.
    let at = |seconds: f64| f64::from(run.traces[0][((seconds - run.first) / run.every).round() as usize]) * run.level;
    let between = 2.0 * LONG + (short + long) / 2.0;
    assert!((at(between) - 0.25).abs() < 2e-3, "{}", at(between));
    assert!((run.level - 0.5).abs() < 1e-12 && run.quiet);
}

#[test]
fn spots_are_found_all_along_a_line() {
    let net = network(50.0, vec![line(0, 1, &[part(LONG, 50.0)])], &[(1, Some(50.0), 0.0)]);
    let run = run(&net, &[0, 1], &AtomicBool::new(false)).unwrap();
    for share in [0.0, 0.1, 0.5, 0.77, 1.0] {
        let (spot, part) = run.spot(0, share);
        for (i, picture) in run.pictures.iter().enumerate() {
            let [a, b] = [0, 1].map(|next| picture[spot as usize + next]);
            let seconds = run.first + run.every * i as f64;
            let wanted = edge(seconds - share * LONG) as f32;
            assert!((a + (b - a) * part - wanted).abs() < 1e-3, "{share} at {seconds:e}");
        }
    }
}

#[test]
fn a_line_too_short_to_count_is_a_place_and_work_can_be_stopped() {
    let lines = vec![line(0, 1, &[part(1e-15, 50.0)]), line(1, 2, &[part(LONG, 50.0)])];
    let net = network(50.0, lines, &[(2, Some(50.0), 0.0)]);
    check("behind next to nothing", &net, 2, |t| edge(t - LONG) / 2.0);
    let run = run(&net, &[0, 1], &AtomicBool::new(false)).unwrap();
    assert_eq!(run.traces[0], run.traces[1]);
    assert!(run.pictures.iter().all(|picture| picture[0] == picture[1]) && run.spot(0, 0.5).0 == 0);
    assert!(super::run(&net, &[], &AtomicBool::new(true)).is_none());
}

#[test]
fn ringing_that_does_not_end_is_cut_off_and_says_so() {
    // Next to no resistance anywhere: each echo is as good as the last.
    let net = network(1e-3, vec![line(0, 1, &[part(20.0 * LONG, 60.0)])], &[]);
    let run = run(&net, &[1], &AtomicBool::new(false)).unwrap();
    assert!(!run.quiet && run.pictures.len() <= 2001);
    assert!((run.readings[0].overshoot - 1.0).abs() < 1e-3);
    // The pictures stay the same time apart, however many were let go.
    let halfway = |i: usize| (run.traces[0][i] - 1.0) * (run.traces[0][i + 1] - 1.0) < 0.0;
    let crossings: Vec<f64> = (0..run.traces[0].len() - 1)
        .filter(|&i| halfway(i))
        .map(|i| run.first + run.every * i as f64)
        .collect();
    let apart = crossings.windows(2).map(|w| w[1] - w[0]);
    apart.for_each(|t| assert!((t / (40.0 * LONG) - 1.0).abs() < 0.02, "{t:e}"));
}
