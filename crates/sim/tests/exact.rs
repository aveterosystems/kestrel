//! Checks against answers that are known on paper. The formulas and their sources are in
//! docs/SIMULATION.md. Run with `--nocapture` to see the table.

mod common;
use std::f64::consts::{PI, TAU};

use common::*;
use ecad_model::*;
use ecad_sim::*;

const RHO: f64 = 1.7241e-8;
/// Copper carries this much heat in the solver, W/mK.
const K: f64 = 390.0;

fn setup() -> Setup {
    let mut s = Setup::default();
    s.air.ambient_c = 20.0;
    // A perfect joint, as the formulas assume.
    s.copper.joint = 1e-15;
    s
}

fn spot(pad: &str) -> Spot {
    Spot::Pins(pins("X", pad, "A"))
}

fn say(name: &str, got: f64, exact: f64, estimate: f64) -> f64 {
    let error = got / exact - 1.0;
    println!(
        "{name:40} {got:10.5} {exact:10.5} {:+8.3} % (estimated {:.3} %)",
        error * 100.0,
        estimate * 100.0
    );
    error.abs()
}

/// Ohms from pad 1 to pad 2 of X. The true error must stay below the estimated one.
fn ohms(b: &Board, name: &str, exact: f64) {
    for error in [0.01, 0.002] {
        let aim = Aim {
            error,
            ..Default::default()
        };
        let r = Solver::new(b)
            .resistance(&setup(), &spot("1"), &spot("2"), &aim, &Control::default())
            .unwrap();
        let wrong = say(name, r.ohms * 1e3, exact * 1e3, r.error);
        assert!(wrong <= r.error, "{name}: off by {wrong}, estimated {}", r.error);
        assert!(wrong < error, "{name}: off by {wrong}");
    }
}

const SQUARE: f64 = RHO / 35e-6;

#[test]
fn straight_strip() {
    let mut b = board(1, 35.0, 1.6);
    // Contacts across the whole width, so the current is even.
    copper(&mut b, A, F, vec![slab(0.0, 0.0, 52.0, 2.0)]);
    let p = |n, x| smd(n, Point::mm(x, 1.0), PadShape::Rect, 1.0, 2.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![p("1", 0.5), p("2", 51.5)]));
    ohms(&b, "strip, mΩ", 25.0 * SQUARE);
}

fn ring_pad(name: &str, inner: f64, outer: f64, layer: LayerId) -> Pad {
    let mut p = smd(
        name,
        Point::mm(outer - 1.0, 0.0),
        PadShape::Circle,
        0.002,
        0.002,
        A,
        layer,
    );
    let rings = vec![round(1.0 - outer, 0.0, outer, 256), round(1.0 - outer, 0.0, inner, 256)];
    let solid = Shape {
        kind: ShapeKind::Polygon(rings),
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::Solid,
        layer,
        net: A,
        src: None,
    };
    p.shape = PadShape::Custom {
        rect: false,
        parts: vec![solid],
    };
    p
}

#[test]
fn ring_from_inner_to_outer_edge() {
    let mut b = board(1, 35.0, 1.6);
    copper(&mut b, A, F, vec![round(0.0, 0.0, 10.0, 256)]);
    let inner = smd("1", Point::ZERO, PadShape::Circle, 2.0, 2.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![inner, ring_pad("2", 8.0, 10.0, F)]));
    ohms(&b, "ring, mΩ", 8f64.ln() / TAU * SQUARE);
}

#[test]
fn right_angled_corner() {
    let mut b = board(1, 35.0, 1.6);
    let l = [(0., 0.), (12., 0.), (12., 1.), (1., 1.), (1., 12.), (0., 12.)];
    copper(&mut b, A, F, vec![l.map(|(x, y)| Point::mm(x, y)).to_vec()]);
    let end = |n, x, y| smd(n, Point::mm(x, y), PadShape::Rect, 1.0, 1.0, A, F);
    add(
        &mut b,
        part("X", Point::ZERO, vec![end("1", 11.5, 0.5), end("2", 0.5, 11.5)]),
    );
    ohms(&b, "corner, mΩ", (20.0 + 0.5587) * SQUARE);
}

#[test]
fn two_round_contacts_on_a_sheet() {
    let mut b = board(1, 35.0, 1.6);
    copper(&mut b, A, F, vec![round(0.0, 0.0, 40.0, 720)]);
    let c = |n, x| smd(n, Point::mm(x, 0.0), PadShape::Circle, 1.0, 1.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![c("1", -5.0), c("2", 5.0)]));
    let x = (5.0f64 / 40.0).powi(2);
    ohms(
        &b,
        "two contacts, mΩ",
        (10f64.acosh() + ((1.0 + x) / (1.0 - x)).ln()) / PI * SQUARE,
    );
}

#[test]
fn via_through_four_layers() {
    let mut b = board(4, 35.0, 0.5);
    let last = LayerId(3);
    for l in 0..4 {
        copper(&mut b, A, LayerId(l), vec![round(0.0, 0.0, 10.0, 256)]);
    }
    via(&mut b, A, Point::ZERO, 0.6, 0.3);
    add(
        &mut b,
        part(
            "X",
            Point::ZERO,
            vec![ring_pad("1", 8.0, 10.0, F), ring_pad("2", 8.0, 10.0, last)],
        ),
    );
    // Two sheets from the wall of the hole outwards, and the plating between them.
    let barrel = RHO * 3.0 * 0.535e-3 / (PI * 20e-6 * 0.32e-3);
    ohms(&b, "via, mΩ", 2.0 * (8f64 / 0.15).ln() / TAU * SQUARE + barrel);
}

// ---- Heat ----

/// The same film on both faces and no radiation, so that the formulas hold.
fn cooled(h: f64) -> Setup {
    let mut s = setup();
    s.air.film = Some([h, h]);
    s.air.emissivity = 0.0;
    s
}

fn heated(mut s: Setup, watts: f64) -> Setup {
    s.parts.push(PartHeat {
        part: "X".into(),
        watts,
        ..Default::default()
    });
    s
}

fn heat(b: &Board, s: &Setup) -> Heat {
    let aim = Aim {
        error: 0.002,
        ..Default::default()
    };
    let r = Solver::new(b)
        .solve(s, Study::Heat, &aim, &Control::default(), |_| ())
        .unwrap();
    let h = (**r.heat.as_ref().unwrap()).clone();
    assert!(h.imbalance < 1e-5, "{}", h.imbalance);
    h
}

/// Rise above 20 °C on the top layer.
fn rise(h: &Heat, x: f64, y: f64) -> f64 {
    h.at(F, Point::mm(x, y)).unwrap() - 20.0
}

#[test]
fn evenly_heated_plate() {
    // Thick enough that the cooler edges do not matter.
    let mut b = board(2, 1000.0, 0.5);
    edge(&mut b, slab(0.0, 0.0, 100.0, 80.0));
    for l in [F, LayerId(1)] {
        copper(&mut b, A, l, vec![slab(0.0, 0.0, 100.0, 80.0)]);
    }
    let whole = smd("1", Point::mm(50.0, 40.0), PadShape::Rect, 100.0, 80.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![whole]));
    // The far face is a little cooler, by the laminate between.
    let far = 1.0 / (1.0 + 10.0 * 0.5e-3 / 0.29);
    let faces = 0.1 * 0.08 * (1.0 + far) + 0.36 * 2.5e-3 * (1.0 + far) / 2.0;
    let h = heat(&b, &heated(cooled(10.0), 4.0));
    assert!(say("plate, K", rise(&h, 30.0, 20.0), 4.0 / (10.0 * faces), h.error) < 1e-3);

    // Radiation alone, from black faces.
    let mut s = heated(cooled(0.0), 4.0);
    s.air.emissivity = 1.0;
    let h = heat(&b, &s);
    // The two faces and the laminate between them settle where all of the heat is shed.
    let glow = |t: f64| 5.670374e-8 * (t.powi(4) - 293.15f64.powi(4));
    let split = |lo: f64, hi: f64, high: &dyn Fn(f64) -> bool| {
        (0..60).fold((lo, hi), |(lo, hi), _| {
            let mid = (lo + hi) / 2.0;
            if high(mid) { (lo, mid) } else { (mid, hi) }
        })
    };
    let below = |top: f64| split(293.15, top, &|t| glow(t) > (top - t) * 0.29 / 0.5e-3).0;
    let sheds = |top: f64| (glow(top) + glow(below(top))) * (0.1 * 0.08 + 0.36 * 2.5e-3 / 2.0);
    let hot = split(293.15, 500.0, &|t| sheds(t) > 4.0).0;
    assert!(
        say(
            "plate that only radiates, K",
            rise(&h, 30.0, 20.0),
            hot - 293.15,
            h.error
        ) < 1e-3
    );
}

#[test]
fn fin_heated_at_one_end() {
    let mut b = board(2, 35.0, 0.4);
    edge(&mut b, slab(0.0, 0.0, 120.0, 10.0));
    for l in [F, LayerId(1)] {
        copper(&mut b, A, l, vec![slab(0.0, 0.0, 120.0, 10.0)]);
    }
    let end = smd("1", Point::mm(2.0, 5.0), PadShape::Rect, 4.0, 10.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![end]));
    let h = heat(&b, &heated(cooled(10.0), 0.5));
    let (w, t, a) = (10e-3, 0.47e-3, 4e-3);
    // A tip that cools acts like a fin longer by half its thickness.
    let long = 120e-3 + t;
    let carry = (K * 70e-6 + 0.81 * t) * w;
    let m = (10.0 * 2.0 * (w + t) / carry).sqrt();
    let level = 0.5 / (a + t / 2.0) / (carry * m * m);
    let at = |x: f64| level * (m * (a + t / 2.0)).sinh() / (m * long).sinh() * (m * (120e-3 + t / 2.0 - x)).cosh();
    for x in [20.0, 60.0, 115.0] {
        assert!(say(&format!("fin at {x} mm, K"), rise(&h, x, 5.0), at(x * 1e-3), h.error) < 5e-3);
    }
}

/// Modified Bessel functions K0, K1 and I1 by their integrals (Abramowitz and Stegun 9.6.24, 9.6.19).
fn bessel(x: f64) -> (f64, f64, f64) {
    let sum = |end: f64, f: &dyn Fn(f64) -> f64| {
        let n = 20_000;
        let d = end / n as f64;
        (0..n).map(|i| f((i as f64 + 0.5) * d)).sum::<f64>() * d
    };
    let k0 = sum(20.0, &|t| (-x * t.cosh()).exp());
    let k1 = sum(20.0, &|t| (-x * t.cosh()).exp() * t.cosh());
    let i1 = sum(PI, &|t| (x * t.cos()).exp() * t.cos()) / PI;
    (k0, k1, i1)
}

#[test]
fn small_heater_on_a_large_plate() {
    let mut b = board(1, 35.0, 0.2);
    edge(&mut b, slab(-150.0, -150.0, 150.0, 150.0));
    copper(&mut b, A, F, vec![slab(-150.0, -150.0, 150.0, 150.0)]);
    let disc = smd("1", Point::ZERO, PadShape::Circle, 4.0, 4.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![disc]));
    let h = heat(&b, &heated(cooled(10.0), 1.0));
    let sheet = K * 35e-6 + 0.81 * 0.235e-3;
    // The bare face is a little cooler, by the laminate between.
    let m = (10.0 * (1.0 + 1.0 / (1.0 + 10.0 * 0.2e-3 / 0.29)) / sheet).sqrt();
    let a = 2e-3;
    let middle = 1.0 / (PI * a * a * sheet * m * m) * (1.0 - m * a * bessel(m * a).1);
    assert!(say("point heater, middle, K", rise(&h, 0.0, 0.0), middle, h.error) < 5e-3);
    for r in [5.0, 20.0, 50.0] {
        let exact = 1.0 / (TAU * sheet) * 2.0 * bessel(m * a).2 / (m * a) * bessel(m * r * 1e-3).0;
        assert!(
            say(
                &format!("point heater at {r} mm, K"),
                rise(&h, r * 0.6, r * 0.8),
                exact,
                h.error
            ) < 5e-3
        );
    }
}

#[test]
fn heat_through_a_layered_stack() {
    let mut b = board(4, 35.0, 0.5);
    let whole = || slab(0.0, 0.0, 400.0, 400.0);
    edge(&mut b, whole());
    for l in 0..4 {
        copper(&mut b, A, LayerId(l), vec![whole()]);
    }
    let pad = smd("1", Point::mm(200.0, 200.0), PadShape::Rect, 400.0, 400.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(0.0), 100.0);
    s.air.film = Some([0.0, 50.0]);
    s.parts[0].junction_to_board = Some(0.2);
    let h = heat(&b, &s);
    let bottom = h.at(LayerId(3), Point::mm(200.0, 200.0)).unwrap() - 20.0;
    // Far from the edges, what crosses is what the bottom gives off there.
    let slabs = 50.0 * bottom * 1.5e-3 / 0.29;
    assert!(
        say(
            "stack, top to bottom, K",
            rise(&h, 200.0, 200.0) - bottom,
            slabs,
            h.error
        ) < 5e-3
    );
    let inside = h.parts[0].junction.unwrap() - h.parts[0].board;
    assert!(say("junction to board, K", inside, 20.0, h.error) < 1e-6);
}

/// A strip above a cooled plane sheds more than its own width would, as heat fans out at its edges.
#[test]
fn narrow_copper_over_a_cooled_plane() {
    let watts_per_kelvin = |wide: f64, long: f64| {
        let mut b = board(2, 35.0, 1.5);
        edge(&mut b, slab(-60.0, -15.0, 60.0, 15.0));
        copper(&mut b, A, LayerId(1), vec![slab(-60.0, -15.0, 60.0, 15.0)]);
        let strip = smd("1", Point::ZERO, PadShape::Rect, long, wide, A, F);
        add(&mut b, part("X", Point::ZERO, vec![strip]));
        let mut s = heated(cooled(0.0), 1.0);
        s.air.film = Some([0.0, 1e6]);
        let h = heat(&b, &s);
        (1.0 / (h.parts[0].board - 20.0), h.error)
    };
    // Complete elliptic integral of the first kind, by the arithmetic-geometric mean.
    let whole = |k: f64| {
        let (mut a, mut g) = (1.0, (1.0 - k * k).sqrt());
        (0..40).for_each(|_| (a, g) = ((a + g) / 2.0, (a * g).sqrt()));
        PI / 2.0 / a
    };
    for wide in [0.2, 0.5, 2.0] {
        // The ends cancel between a long strip and a short one.
        let ((long, error), (short, _)) = (watts_per_kelvin(wide, 80.0), watts_per_kelvin(wide, 40.0));
        // 0.81 W/mK along and 0.29 through act like an even laminate that much thicker.
        let k = (PI * wide / (4.0 * 1.5 * (0.81f64 / 0.29).sqrt())).tanh();
        let exact = 0.04 * (0.81f64 * 0.29).sqrt() * 2.0 * whole(k) / whole((1.0 - k * k).sqrt());
        let name = format!("{wide} mm strip over a plane, W/K");
        assert!(say(&name, long - short, exact, error) < 0.01);
    }
}

/// Thermal vias under a pad: the heat goes through the plating and the laminate side by side.
#[test]
fn heat_through_vias() {
    let mut b = board(2, 35.0, 1.5);
    let whole = || slab(0.0, 0.0, 20.0, 20.0);
    edge(&mut b, whole());
    copper(&mut b, A, F, vec![whole()]);
    copper(&mut b, A, LayerId(1), vec![whole()]);
    for i in 0..400 {
        via(
            &mut b,
            A,
            Point::mm(0.5 + (i % 20) as f64, 0.5 + (i / 20) as f64),
            0.6,
            0.3,
        );
    }
    let pad = smd("1", Point::mm(10.0, 10.0), PadShape::Rect, 20.0, 20.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(0.0), 10.0);
    s.air.film = Some([0.0, 500.0]);
    let h = heat(&b, &s);
    // Each via serves a cell of one square millimetre. Heat gathers through the copper around it,
    // taken as a disc of the same area, on both layers.
    let (r, far, sheet) = (0.15e-3f64, (1e-6 / PI).sqrt(), K * 35e-6 + 0.81 * 0.75e-3);
    let n = 2000;
    let mean = |f: &dyn Fn(f64) -> f64| {
        let d = (far - r) / n as f64;
        (0..n)
            .map(|i| r + (i as f64 + 0.5) * d)
            .map(|x| f(x) * TAU * x * d)
            .sum::<f64>()
    };
    let gather = mean(&|x| (far * far * (x / r).ln() - (x * x - r * r) / 2.0) / (2.0 * sheet)) / 1e-12;
    let via = 1.0 / (1.5e-3 / (K * PI * 20e-6 * 0.32e-3) + 2.0 * gather);
    let conduct = 400.0 * (via + 0.29 * 1e-6 / 1.5e-3);
    // The edges take their share evenly from top to bottom.
    let through = h.out[1] + h.out[2] / 2.0;
    let bottom = h.out[1] / (500.0 * 4e-4);
    let got = h.parts[0].board - 20.0 - bottom;
    assert!(say("400 vias, top to bottom, K", got, through / conduct, h.error) < 0.03);
}

/// A single via gives its heat to the laminate it goes through, like a fin that ends at the far side.
#[test]
fn via_warms_the_laminate_around_it() {
    let mut b = board(2, 35.0, 4.0);
    edge(&mut b, round(0.0, 0.0, 60.0, 256));
    via(&mut b, A, Point::ZERO, 1.02, 1.0);
    let pad = smd("1", Point::ZERO, PadShape::Circle, 1.02, 1.02, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(20.0), 0.1);
    s.copper.plating_um = 200.0;
    let h = heat(&b, &s);
    // The laminate is a plate cooled on both faces, a little warmer inside than on them.
    let film: f64 = 1.0 / (1.0 / 20.0 + 4e-3 / 6.0 / 0.29);
    let mr = (2.0 * film / (0.81 * 4e-3)).sqrt() * 0.5e-3;
    let sideways = TAU * 0.81 * mr * bessel(mr).1 / bessel(mr).0;
    let along = K * PI * 0.2e-3 * 1.2e-3;
    let shed = (sideways * along).sqrt() * ((sideways / along).sqrt() * 4e-3).tanh();
    let got = h.parts[0].board - 20.0;
    assert!(say("via in a disc of laminate, K", got, 0.1 / shed, h.error) < 0.02);
}

fn warm_strip(amps: f64) -> (Board, Setup) {
    let mut b = board(1, 35.0, 0.2);
    edge(&mut b, slab(0.0, 0.0, 102.0, 5.0));
    copper(&mut b, A, F, vec![slab(0.0, 0.0, 102.0, 5.0)]);
    let p = |n, x| smd(n, Point::mm(x, 2.5), PadShape::Rect, 1.0, 5.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![p("1", 0.5), p("2", 101.5)]));
    let mut s = cooled(10.0);
    // One net joins both ends, so the load hangs between two pads of the strip.
    s.sources.push(Supply {
        name: "S".into(),
        volts: 1.0,
        from: pins("X", "1", "A"),
        ..Default::default()
    });
    s.loads.push(Load {
        name: "L".into(),
        draws: Demand::Amps(amps),
        from: pins("X", "2", "A"),
        ..Default::default()
    });
    (b, s)
}

#[test]
fn strip_that_warms_itself() {
    let (b, s) = warm_strip(8.0);
    let aim = Aim {
        error: 0.002,
        ..Default::default()
    };
    let r = Solver::new(&b)
        .solve(&s, Study::Both, &aim, &Control::default(), |_| ())
        .unwrap();
    let (h, p) = (r.heat.unwrap(), r.power.unwrap());
    let per_metre = 64.0 * RHO / (35e-6 * 5e-3);
    // The bare face is a little cooler, by the laminate between.
    let sheds = 10.0 * (1.0 + 1.0 / (1.0 + 10.0 * 0.2e-3 / 0.29)) * (5e-3 + 0.235e-3);
    let net = sheds - 0.00393 * per_metre;
    // The contacts, 1 mm at each end, make no heat of their own and cool the rest a little.
    let carry = (K * 35e-6 + 0.81 * 0.235e-3) * 5e-3;
    let (inner, outer) = ((net / carry).sqrt(), (sheds / carry).sqrt());
    let (half, end) = (50e-3, 1e-3 + 0.235e-3 / 2.0);
    let pull = outer * (outer * end).tanh();
    let dip = pull / (inner * (inner * half).sinh() + pull * (inner * half).cosh());
    let exact = per_metre / net * (1.0 - dip);
    assert!(say("strip that warms itself, K", rise(&h, 51.0, 2.5), exact, h.error) < 5e-3);
    assert!(
        (h.from_copper - p.loss).abs() < 1e-3 * p.loss,
        "{} {}",
        h.from_copper,
        p.loss
    );

    // Past the current where warming outruns cooling, there is no temperature to give.
    let limit = (sheds / (0.00393 * per_metre / 64.0)).sqrt();
    let (b, s) = warm_strip(limit * 1.1);
    match Solver::new(&b).solve(&s, Study::Both, &aim, &Control::default(), |_| ()) {
        Err(Failure::Problems(p)) => assert!(p[0].text.contains("cannot shed"), "{p:?}"),
        other => panic!("{other:?}"),
    }
}
