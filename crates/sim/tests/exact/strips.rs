//! Heat along a strip, off its edges, and from its own current.

use std::f64::consts::PI;

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{K, RHO, cooled, heat, heated, rise, say};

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
        assert!(say(&name, long - short, exact, error) < 0.02);
    }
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
        Err(Failure::Problems(p)) => assert!(p[0].text.contains("Too much heat"), "{p:?}"),
        other => panic!("{other:?}"),
    }
}
