//! What the solvers do with real setups: loads, necks, series parts, faults and stopping.

mod common;
use std::sync::atomic::{AtomicBool, Ordering};

use common::*;
use ecad_model::*;
use ecad_sim::*;

const SQUARE: f64 = 1.7241e-8 / 35e-6;
const B: LayerId = LayerId(1);

/// A supply strip on top and its return below, 40 squares each, from J1 on the left to U1 on the
/// right.
fn pair() -> (Board, Setup) {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(-1.0, -1.0, 42.0, 2.0));
    for (net, layer) in [(A, F), (GND, B)] {
        copper(&mut b, net, layer, vec![slab(0.0, 0.0, 41.0, 1.0)]);
    }
    let ends = |x| {
        vec![
            smd("1", Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, A, F),
            smd("2", Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, GND, B),
        ]
    };
    add(&mut b, part("J1", Point::ZERO, ends(0.25)));
    add(&mut b, part("U1", Point::ZERO, ends(40.75)));
    let mut s = Setup::default();
    s.air.ambient_c = 20.0;
    s.copper.joint = 1e-15;
    s.sources = vec![Supply {
        name: "Input".into(),
        volts: 1.0,
        ohms: 0.01,
        from: pins("J1", "1", "A"),
        to: Some(pins("J1", "2", "GND")),
        ..Default::default()
    }];
    s.loads = vec![Load {
        name: "Chip".into(),
        draws: Demand::Amps(2.0),
        from: pins("U1", "1", "A"),
        to: Some(pins("U1", "2", "GND")),
        pin_ohms: None,
    }];
    (b, s)
}

fn solve(b: &Board, s: &Setup, study: Study) -> Result<Results, Failure> {
    let aim = Aim {
        error: 0.002,
        ..Default::default()
    };
    Solver::new(b).solve(s, study, &aim, &Control::default(), |_| ())
}

fn complaint(b: &Board, s: &Setup, study: Study) -> String {
    match solve(b, s, study) {
        Err(Failure::Problems(p)) => p.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" | "),
        other => panic!("{other:?}"),
    }
}

fn close(got: f64, want: f64, share: f64) {
    assert!((got / want - 1.0).abs() < share, "{got} instead of {want}");
}

#[test]
fn the_supply_and_its_return_both_drop() {
    let (b, s) = pair();
    let r = solve(&b, &s, Study::Power).unwrap();
    let p = r.power.unwrap();
    // Current leaves a perfect joint at its inner edge, so 40 squares each way.
    let copper = 2.0 * 40.0 * SQUARE;
    let drop = 1.0 - p.loads[0].volts;
    close(drop, 2.0 * (0.01 + copper), 0.002);
    close(p.sources[0].amps, 2.0, 1e-6);
    close(p.loss, 4.0 * copper, 0.002);
    close(p.layers.iter().map(|l| l.watts).sum::<f64>(), p.loss, 0.01);
    // 2 A through 1 mm of 35 µm.
    let map = p.maps.iter().find(|m| m.net == Some(A)).unwrap();
    close(map.at(Point::mm(20.0, 0.5)).unwrap().1, 2.0 / 0.035, 1e-3);
    // The corners say the same as the squares where the current is even.
    let middle = map
        .squares()
        .zip(map.densities())
        .filter(|(s, _)| (15e6..25e6).contains(&s.min[0]));
    let mut seen = 0;
    for (_, corners) in middle {
        corners.iter().for_each(|d| close(f64::from(*d), 2.0 / 0.035, 1e-3));
        seen += 1;
    }
    assert!(seen > 4);
    assert!(r.last && !r.assumptions.is_empty() && !r.left_out.is_empty());
}

#[test]
fn constant_power_draws_more_as_the_voltage_falls() {
    let (b, mut s) = pair();
    let ohms = {
        let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
        (1.0 - p.loads[0].volts) / 2.0
    };
    s.loads[0].draws = Demand::Watts(3.0);
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    // The higher root of v (1 - v) = P R.
    close(p.loads[0].volts, (1.0 + (1.0 - 12.0 * ohms).sqrt()) / 2.0, 1e-4);
    // More than a quarter of V²/R can never arrive.
    s.loads[0].draws = Demand::Watts(0.3 / ohms);
    assert!(complaint(&b, &s, Study::Power).contains("Chip asks for more power"));
}

#[test]
fn a_neck_counts_the_current_across_it() {
    let (mut b, mut s) = pair();
    // A second way round, half as wide, over the same length.
    for way in [
        slab(0.0, 0.9, 1.0, 3.0),
        slab(40.0, 0.9, 41.0, 3.0),
        slab(0.0, 2.5, 41.0, 3.0),
    ] {
        copper(&mut b, A, F, vec![way]);
    }
    let neck = |name: &str, y0, y1| Neck {
        name: name.into(),
        net: "A".into(),
        layer: "F.Cu".into(),
        ends: [Point::mm(20.3, y0), Point::mm(20.3, y1)],
    };
    s.necks = vec![
        neck("wide", -0.5, 1.5),
        neck("narrow", 2.0, 3.5),
        neck("both", -0.5, 3.5),
    ];
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(p.necks[0] + p.necks[1], 2.0, 1e-6);
    close(p.necks[2], 2.0, 1e-6);
    assert!(p.necks[0] > 2.0 * p.necks[1] && p.necks[1] > 0.4, "{:?}", p.necks);
}

#[test]
fn a_part_in_series_passes_current_on() {
    let (mut b, mut s) = pair();
    let two = NetId(3);
    // A bead from net A to net B, close to the chip, which now sits on B.
    copper(&mut b, two, F, vec![slab(50.0, 0.0, 60.0, 1.0)]);
    let pad = |n, x, net| smd(n, Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, net, F);
    add(
        &mut b,
        part("L1", Point::ZERO, vec![pad("1", 40.75, A), pad("2", 50.25, two)]),
    );
    add(&mut b, part("U2", Point::ZERO, vec![pad("1", 59.75, two)]));
    s.sources.push(Supply {
        name: "Bead".into(),
        volts: 0.0,
        ohms: 0.05,
        from: pins("L1", "1", "A"),
        to: Some(pins("L1", "2", "B")),
        ..Default::default()
    });
    s.loads[0].from = pins("U2", "1", "B");
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(
        1.0 - p.loads[0].volts,
        2.0 * (0.06 + (40.0 * 2.0 + 9.0) * SQUARE),
        0.002,
    );
    close(p.sources[1].amps.abs(), 2.0, 1e-6);
}

#[test]
fn pins_share_by_resistance_or_evenly() {
    let (mut b, mut s) = pair();
    // The chip gets a second supply pad a long way further along.
    copper(&mut b, A, F, vec![slab(40.0, 0.0, 81.0, 1.0)]);
    let near = smd("1", Point::mm(40.75, 0.5), PadShape::Rect, 0.5, 1.0, A, F);
    let far = smd("1", Point::mm(80.75, 0.5), PadShape::Rect, 0.5, 1.0, A, F);
    add(&mut b, part("U3", Point::ZERO, vec![near, far]));
    s.loads[0].from = pins("U3", "1", "A");
    s.necks = vec![Neck {
        name: "far".into(),
        net: "A".into(),
        layer: "F.Cu".into(),
        ends: [Point::mm(60.3, -0.5), Point::mm(60.3, 1.5)],
    }];
    let even = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(even.necks[0], 1.0, 1e-6);
    s.loads[0].pin_ohms = Some(0.01);
    let shared = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(shared.necks[0], 2.0 * 0.01 / (0.02 + 39.75 * SQUARE), 0.01);
}

#[test]
fn faults_are_told_in_words_that_help() {
    let (b, s) = pair();
    let told = |b: &Board, s: &Setup, study, want: &str| {
        let text = complaint(b, s, study);
        assert!(text.contains(want), "“{text}” does not say “{want}”");
    };

    let mut bare = b.clone();
    bare.stackup = Default::default();
    told(&bare, &s, Study::Both, "no physical stackup");
    let mut flat = b.clone();
    std::sync::Arc::make_mut(&mut flat.stackup)[0].thickness = 0;
    told(&flat, &s, Study::Power, "The copper on F.Cu has no thickness");

    let mut none = s.clone();
    none.sources.clear();
    told(&b, &none, Study::Power, "There is no source");
    let mut other = s.clone();
    other.loads[0].from.part = "U9".into();
    told(&b, &other, Study::Power, "no part called U9");

    // An island: its load has nothing to feed it.
    let mut cut = b.clone();
    copper(&mut cut, A, F, vec![slab(50.0, 0.0, 60.0, 1.0)]);
    add(
        &mut cut,
        part(
            "U5",
            Point::ZERO,
            vec![smd("1", Point::mm(55.0, 0.5), PadShape::Rect, 0.5, 0.5, A, F)],
        ),
    );
    let mut lost = s.clone();
    lost.loads[0].from = pins("U5", "1", "A");
    told(
        &cut,
        &lost,
        Study::Power,
        "Chip on A is not joined to any source by copper",
    );

    let mut open = s.clone();
    open.loads[0].to = None;
    told(&b, &open, Study::Power, "does not say where its current returns");

    let mut tiny = b.clone();
    via(&mut tiny, A, Point::mm(20.0, 0.5), 0.6, 0.00001);
    told(&tiny, &s, Study::Power, "cannot be made");
    // With a size for it, it is the same as a board that has that size.
    let mut sized = s.clone();
    sized.copper.unset_hole_mm = Some(0.3);
    let mut real = b.clone();
    via(&mut real, A, Point::mm(20.0, 0.5), 0.6, 0.3);
    let volts = |b: &Board, s: &Setup| solve(b, s, Study::Power).unwrap().power.unwrap().loads[0].volts;
    assert_eq!(volts(&tiny, &sized), volts(&real, &s));

    let mut empty = b.clone();
    let zone = Zone {
        name: None,
        net: GND,
        layers: [F].into_iter().collect(),
        outline: vec![slab(0.0, 0.0, 5.0, 5.0)],
        fills: vec![],
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Spokes,
        spoke_gap: 0,
        spoke_width: 0,
        keepout: None,
        teardrop: false,
        locked: false,
        src: None,
    };
    std::sync::Arc::make_mut(&mut empty.zones).push(zone.into());
    told(&empty, &s, Study::Power, "has never been filled");

    told(&b, &s, Study::Heat, "Nothing gives off heat");
    let mut open = b.clone();
    std::sync::Arc::make_mut(&mut open.shapes).retain(|s| s.net != NetId::NONE);
    told(&open, &s, Study::Both, "has no outline");
    let mut gap = b.clone();
    let shapes = std::sync::Arc::make_mut(&mut gap.shapes);
    let first = shapes.iter().position(|s| s.net == NetId::NONE).unwrap();
    shapes.remove(first);
    told(&gap, &s, Study::Both, "The board outline is open");
}

#[test]
fn a_changed_load_gives_the_same_answer_as_a_fresh_start() {
    let (b, mut s) = pair();
    let aim = Aim::default();
    let mut kept = Solver::new(&b);
    let first = kept.solve(&s, Study::Both, &aim, &Control::default(), |_| ()).unwrap();
    s.loads[0].draws = Demand::Amps(3.0);
    s.air.ambient_c = 50.0;
    let again = kept.solve(&s, Study::Both, &aim, &Control::default(), |_| ()).unwrap();
    let fresh = Solver::new(&b)
        .solve(&s, Study::Both, &aim, &Control::default(), |_| ())
        .unwrap();
    let volts = |r: &Results| 1.0 - r.power.as_ref().unwrap().loads[0].volts;
    close(volts(&again), volts(&fresh), 0.01);
    assert!(volts(&again) > 1.5 * volts(&first));
    let hottest = |r: &Results| r.heat.as_ref().unwrap().hottest[0].celsius;
    close(hottest(&again) - 50.0, hottest(&fresh) - 50.0, 0.01);
    assert!(hottest(&again) > 50.0);
    // Going back to power alone must drop the warmth of the last run.
    let cold = kept.solve(&s, Study::Power, &aim, &Control::default(), |_| ()).unwrap();
    assert!(volts(&cold) < volts(&again));
}

#[test]
fn stopping_ends_a_solve_and_leaves_the_solver_usable() {
    let (b, s) = pair();
    let mut solver = Solver::new(&b);
    let stop = AtomicBool::new(false);
    // Stopped at every step in turn.
    let steps = std::sync::atomic::AtomicUsize::new(0);
    for at in 0..12 {
        steps.store(0, Ordering::Relaxed);
        stop.store(false, Ordering::Relaxed);
        let tell = |_: &'static str| {
            if steps.fetch_add(1, Ordering::Relaxed) == at {
                stop.store(true, Ordering::Relaxed);
            }
        };
        let control = Control {
            stop: Some(&stop),
            progress: Some(&tell),
        };
        let r = solver.solve(&s, Study::Both, &Aim::default(), &control, |_| ());
        assert!(
            matches!(r, Err(Failure::Stopped)) || steps.load(Ordering::Relaxed) <= at,
            "step {at}"
        );
    }
    let r = solver
        .solve(&s, Study::Both, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    let fresh = solve(&b, &s, Study::Both).unwrap();
    close(r.power.unwrap().loss, fresh.power.unwrap().loss, 0.02);
}

/// A via that only passes through a plane must not hand it any heat, nor current.
#[test]
fn a_via_passes_a_plane_it_does_not_touch() {
    let run = |touches: bool| {
        let mut b = board(3, 35.0, 0.5);
        edge(&mut b, slab(0.0, 0.0, 30.0, 30.0));
        copper(&mut b, A, F, vec![slab(5.0, 5.0, 25.0, 25.0)]);
        copper(&mut b, A, LayerId(2), vec![slab(14.0, 14.0, 16.0, 16.0)]);
        let mut plane = vec![slab(0.0, 0.0, 30.0, 30.0)];
        if !touches {
            plane.push(round(15.0, 15.0, 0.5, 64));
        }
        copper(&mut b, GND, LayerId(1), plane);
        via(&mut b, A, Point::mm(15.0, 15.0), 0.6, 0.3);
        add(
            &mut b,
            part(
                "X",
                Point::ZERO,
                vec![smd("1", Point::mm(15.0, 15.0), PadShape::Rect, 2.0, 2.0, A, F)],
            ),
        );
        let heater = PartHeat {
            part: "X".into(),
            watts: 1.0,
            ..Default::default()
        };
        let s = Setup {
            parts: vec![heater],
            ..Default::default()
        };
        solve(&b, &s, Study::Heat).unwrap().heat.unwrap().parts[0].board
    };
    let (through, joined) = (run(false), run(true));
    assert!(through > joined + 0.5, "{through} {joined}");
}

#[test]
fn the_background_answers_the_newest_question() {
    let (b, mut s) = pair();
    let (send, news) = std::sync::mpsc::channel();
    let runner = Background::new(move |n, news| _ = send.send((n, news))).unwrap();
    for amps in 1..=20 {
        s.loads[0].draws = Demand::Amps(amps as f64 / 10.0);
        runner.ask(&b, s.clone(), Study::Both, Aim::default());
    }
    let wait = || news.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    let last = loop {
        match wait() {
            (20, News::Answer(r)) if r.last => break r,
            (_, News::Failed(e)) => panic!("{e:?}"),
            _ => {}
        }
    };
    assert_eq!(last.power.unwrap().loads[0].amps, 2.0);
    s.sources.clear();
    runner.ask(&b, s, Study::Power, Aim::default());
    assert!(matches!(wait(), (21, News::Failed(Failure::Problems(_)))));
    // The thread ends with its owner, and with it the channel.
    drop(runner);
    assert!(news.recv_timeout(std::time::Duration::from_secs(60)).is_err());
}
