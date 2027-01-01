//! The near field and the pattern against exact answers and NEC-2.

use std::f64::consts::PI;

use ecad_model::{Point, Rect};
use rustfft::num_complex::Complex64;

use super::{LIGHT, Pattern, decibels, field_at, field_map, loop_field, static_within};
use crate::loops::{Currents, Level, length};

/// A wire on squares of this many metres, in a plane of its own. It ends where it starts.
const SIDE: f64 = 1e-4;

/// One ampere along a closed line through some points, in metres from the middle of the board.
fn wire(points: &[[f64; 2]]) -> Currents {
    let reach = points.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs())) + 2.0 * SIDE;
    let columns = (2.0 * reach / SIDE) as usize + 2;
    let mut squares = vec![[0.0f64; 2]; columns * columns];
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let along = [0, 1].map(|k| b[k] - a[k]);
        let count = (along[0].hypot(along[1]) / (SIDE / 4.0)).ceil();
        for n in 0..count as usize {
            let place = [0, 1].map(|k| (a[k] + along[k] * (n as f64 + 0.5) / count + reach) / SIDE);
            let [x, y] = place.map(f64::fract);
            let corner = place[1] as usize * columns + place[0] as usize;
            let shares = [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y];
            for (next, share) in [0, 1, columns, columns + 1].into_iter().zip(shares) {
                (0..2).for_each(|k| squares[corner + next][k] += along[k] / count * share);
            }
        }
    }
    let level = Level {
        depth: 0.0,
        squares: squares.into_iter().map(|p| p.map(|v| v as f32)).collect(),
    };
    Currents {
        corner: [-reach * 1e9; 2],
        side: SIDE,
        columns,
        levels: vec![level],
        upright: vec![],
    }
}

fn circle(radius: f64) -> Currents {
    let point = |n: usize| {
        let (sin, cos) = (n as f64 / 720.0 * 2.0 * PI).sin_cos();
        [radius * cos, radius * sin]
    };
    wire(&(0..720).map(point).collect::<Vec<_>>())
}

fn square(side: f64) -> Currents {
    let h = side / 2.0;
    wire(&[[-h, -h], [h, -h], [h, h], [-h, h]])
}

/// The field at x, y and a height, all in metres.
fn over(currents: &Currents, [x, y, height]: [f64; 3]) -> f64 {
    field_at(currents, -height, [x * 1e9, y * 1e9])
}

/// The complete elliptic integrals K and E of a modulus squared, by the arithmetic-geometric mean (M. Abramowitz and
/// I. A. Stegun, *Handbook of Mathematical Functions*, 1964, §17.6).
fn elliptic(square: f64) -> [f64; 2] {
    let (mut a, mut b, mut sum, mut by) = (1.0, (1.0 - square).sqrt(), square / 2.0, 0.5);
    for _ in 0..12 {
        let c = (a - b) / 2.0;
        (a, b) = ((a + b) / 2.0, (a * b).sqrt());
        by *= 2.0;
        sum += by * c * c;
    }
    let first = PI / (2.0 * a);
    [first, first * (1.0 - sum)]
}

/// The field of a ring of wire anywhere (W. R. Smythe, *Static and Dynamic Electricity*, 3rd ed., McGraw-Hill 1968,
/// §7.10).
fn ring(radius: f64, out: f64, z: f64) -> f64 {
    let far = (radius + out).powi(2) + z * z;
    let near = (radius - out).powi(2) + z * z;
    let [k, e] = elliptic(4.0 * radius * out / far);
    let squares = out * out + z * z;
    let by = 1.0 / (2.0 * PI * far.sqrt());
    let along = by * (k + (radius * radius - squares) / near * e);
    let across = match out > 0.0 {
        true => by * z / out * ((radius * radius + squares) / near * e - k),
        false => 0.0,
    };
    along.hypot(across)
}

#[test]
fn a_ring_of_wire_has_its_exact_field_on_its_axis_and_off_it() {
    let radius = 5e-3;
    let currents = circle(radius);
    // On the axis H = I a² / (2 (a² + z²)^³ᐟ²), which the elliptic integrals have to give too.
    for z in [1e-3, 5e-3, 20e-3] {
        let exact = radius * radius / (2.0 * (radius * radius + z * z).powf(1.5));
        assert!((ring(radius, 0.0, z) / exact - 1.0).abs() < 1e-9);
    }
    let mut worst = 0.0f64;
    for out in [0.0, 2e-3, 4e-3, 5e-3, 6e-3, 10e-3, 30e-3] {
        for z in [1e-3, 2e-3, 5e-3, 20e-3, 50e-3] {
            let off = decibels(over(&currents, [out * 0.6, out * 0.8, z])) - decibels(ring(radius, out, z));
            worst = worst.max(off.abs());
        }
    }
    println!("ring of wire: {worst:.3} dB at most");
    assert!(worst < 0.1, "{worst} dB");
}

/// Gathering the current on coarser squares changes next to nothing. Here against the same with none gathered, which is
/// the ring's exact field a height at which its own squares are used.
#[test]
fn the_map_finds_the_strongest_place() {
    let radius = 5e-3;
    let area = Rect::around([Point::mm(-20.0, -20.0), Point::mm(20.0, 20.0)]);
    for z in [1e-3, 3e-3, 10e-3] {
        let map = field_map(&circle(radius), -z, area, 1.0).unwrap();
        let (_, best) = (0..4000)
            .map(|n| (n, ring(radius, n as f64 * 5e-6, z)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let off = decibels(map.strongest.1) - decibels(best);
        assert!(off.abs() < 0.1, "{z}: {off} dB");
        // Between samples it is as good as there.
        let there = map.at(map.strongest.0).unwrap();
        assert!((decibels(there) - decibels(best)).abs() < 0.3, "{z}");
    }
}

/// The strongest field of a small loop's steady current against its whole field, along its axis and across it, at the
/// distance where a steady current is taken to hold and at one and a half times that (Balanis §5.2).
#[test]
fn a_steady_current_holds_within_a_decibel_up_to_half_a_wavelength_over_two_pi() {
    let off = |x: f64| {
        let j = Complex64::i();
        let along = (1.0 + 1.0 / (j * x)) * j * x;
        let across = -(1.0 + 1.0 / (j * x) - 1.0 / (x * x)) * x * x;
        [along, across].map(|field| 20.0 * field.norm().log10())
    };
    for hertz in [30e6, 230e6, 1e9] {
        let x = 2.0 * PI * hertz / LIGHT * static_within(hertz);
        for step in 1..=50 {
            assert!(off(x * f64::from(step) / 50.0).iter().all(|d| d.abs() < 1.0));
        }
        let [along, across] = off(x);
        assert!(
            (along - 0.97).abs() < 0.01 && (across + 0.90).abs() < 0.01,
            "{along}, {across} dB"
        );
        assert!(off(1.5 * x)[0] > 1.9, "it isn't kept any tighter than it has to be");
    }
}

/// A square loop cut into short pieces, each with the whole field of a short current (Balanis §4.2), on planes over it as
/// far out as a steady current is taken to hold.
#[test]
fn on_a_plane_the_steady_field_is_within_a_decibel_of_the_whole_one() {
    let (side, hertz) = (10e-3, 1e9);
    let currents = square(side);
    let within = static_within(hertz);
    let mut worst = 0.0f64;
    for height in [1e-3, 5e-3, 10e-3, 20e-3] {
        for step in 0..60 {
            let away = f64::from(step) * 0.5e-3;
            let at = [away * 0.8, away * 0.6, height];
            if length(at) < within {
                let off = decibels(over(&currents, at)) - decibels(whole_field(side, hertz, at));
                worst = worst.max(off.abs());
            }
        }
    }
    println!("steady against whole field, square loop of 10 mm at 1 GHz: {worst:.2} dB at most");
    assert!(worst < 1.0, "{worst} dB");
}

/// The magnetic field of a square loop with the same current all round, with the time it takes to get there.
fn whole_field(side: f64, hertz: f64, at: [f64; 3]) -> f64 {
    let k = 2.0 * PI * hertz / LIGHT;
    let (half, count) = (side / 2.0, 400);
    let step = side / f64::from(count);
    let mut field = [Complex64::new(0.0, 0.0); 3];
    for n in 0..count {
        let run = (f64::from(n) + 0.5) * step - half;
        let sides = [
            ([run, -half], [1.0, 0.0]),
            ([half, run], [0.0, 1.0]),
            ([-run, half], [-1.0, 0.0]),
            ([-half, -run], [0.0, -1.0]),
        ];
        for (from, [ix, iy]) in sides {
            let [x, y, z] = [at[0] - from[0], at[1] - from[1], at[2]];
            let r = length([x, y, z]);
            let by = (1.0 + Complex64::i() * k * r) * Complex64::from_polar(step / (4.0 * PI * r.powi(3)), -k * r);
            let turned = [iy * z, -ix * z, ix * y - iy * x];
            field.iter_mut().zip(turned).for_each(|(f, t)| *f += by * t);
        }
    }
    field.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

/// What tests/near_field_nec.py prints: the side in millimetres, megahertz, the place in millimetres, and NEC-2's field
/// for one ampere at the feed. At 1 GHz the current of the loop isn't the same all round any more.
const NEC: [(f64, f64, [f64; 3], f64); 18] = [
    (10.0, 30.0, [0.0, 0.0, 2.0], 74.688),
    (10.0, 30.0, [5.0, 0.0, 2.0], 78.849),
    (10.0, 30.0, [5.0, 5.0, 5.0], 19.12),
    (10.0, 30.0, [0.0, 0.0, 20.0], 1.7656),
    (10.0, 30.0, [30.0, 0.0, 10.0], 0.29612),
    (10.0, 30.0, [40.0, 40.0, 20.0], 0.042917),
    (10.0, 300.0, [0.0, 0.0, 2.0], 75.152),
    (10.0, 300.0, [5.0, 0.0, 2.0], 79.346),
    (10.0, 300.0, [5.0, 5.0, 5.0], 19.272),
    (10.0, 300.0, [0.0, 0.0, 20.0], 1.7904),
    (10.0, 300.0, [30.0, 0.0, 10.0], 0.29614),
    (10.0, 300.0, [40.0, 40.0, 20.0], 0.043134),
    (30.0, 30.0, [0.0, 0.0, 2.0], 29.372),
    (30.0, 30.0, [5.0, 0.0, 2.0], 31.513),
    (30.0, 30.0, [5.0, 5.0, 5.0], 28.623),
    (30.0, 30.0, [0.0, 0.0, 20.0], 7.8658),
    (30.0, 30.0, [30.0, 0.0, 10.0], 3.2832),
    (30.0, 30.0, [40.0, 40.0, 20.0], 0.41719),
];

#[test]
fn near_the_loop_the_field_is_that_of_nec() {
    let loops = [(10.0, square(10e-3)), (30.0, square(30e-3))];
    for (side, megahertz, at, nec) in NEC {
        let currents = &loops.iter().find(|l| l.0 == side).unwrap().1;
        let off = decibels(over(currents, at.map(|v| v * 1e-3))) - decibels(nec);
        println!("{side} mm, {megahertz} MHz, {at:?} mm: {off:+.2} dB");
        assert!(off.abs() < 0.25, "{side} mm, {megahertz} MHz, {at:?}: {off} dB");
    }
}

/// What the pattern sends through a sphere far away is what the radiation resistance of a small ring takes from its
/// current, 20 π² (βa)⁴ (Balanis §5.2.3).
#[test]
fn the_pattern_sends_out_what_the_radiation_resistance_takes() {
    let (radius, hertz, far) = (5e-3, 100e6, 1e4);
    let moment = circle(radius).moment();
    // Leant over, so that the sum has to find its way round it.
    let pattern = Pattern::of([moment[2] * 0.6, moment[2] * 0.48, moment[2] * 0.64]).unwrap();
    let most = loop_field(hertz, length(moment), 1.0, far);
    let (rows, turns) = (400, 800);
    let mut watts = 0.0;
    for row in 0..rows {
        let tilt = (f64::from(row) + 0.5) / f64::from(rows) * PI;
        let patch = far * far * tilt.sin() * (PI / f64::from(rows)) * (2.0 * PI / f64::from(turns));
        for turn in 0..turns {
            let (sin, cos) = (f64::from(turn) / f64::from(turns) * 2.0 * PI).sin_cos();
            let field = most * pattern.towards([tilt.sin() * cos, tilt.sin() * sin, tilt.cos()]);
            watts += field * field / (2.0 * 376.730_313) * patch;
        }
    }
    let ohms = 20.0 * PI * PI * (2.0 * PI * hertz / LIGHT * radius).powi(4);
    let off = 10.0 * (watts / (ohms / 2.0)).log10();
    println!("radiated power against the radiation resistance: {off:+.4} dB");
    // 20 π² takes the impedance of free space as 120 π, which is 0.07 % more than it is.
    assert!(off.abs() < 0.01, "{off} dB");
}

#[test]
fn a_pattern_lies_the_way_its_moment_points() {
    // Straight down is the same doughnut as straight up.
    let flat = Pattern::of([0.0, 0.0, 2e-6]).unwrap();
    assert_eq!((flat.axis, flat.lean()), ([-0.0, -0.0, -1.0], 0.0));
    assert!((flat.towards([1.0, 0.0, 0.0]) - 1.0).abs() < 1e-12 && flat.towards([0.0, 0.0, 5.0]) < 1e-6);
    // Along the board, up as it is seen from above.
    let upright = Pattern::of([0.0, -1e-6, 0.0]).unwrap();
    assert!((upright.lean() - 90.0).abs() < 1e-9 && (upright.heading() - 90.0).abs() < 1e-9);
    assert!(Pattern::of([0.0; 3]).is_none());
}

/// Nothing is given where a steady current's field no longer holds.
#[test]
fn a_plane_too_far_off_has_no_map_and_places_too_far_out_have_no_figure() {
    let area = Rect::around([Point::mm(-50.0, -50.0), Point::mm(50.0, 50.0)]);
    let currents = circle(5e-3);
    let within = static_within(1e9);
    assert_eq!(field_map(&currents, -within, area, within), None);
    let map = field_map(&currents, -10e-3, area, within).unwrap();
    assert!(map.at([0.0; 2]).is_some());
    assert_eq!(map.at([25e6, 0.0]), None, "{} mm", within * 1e3);
    let elsewhere = Rect::around([Point::mm(500.0, 0.0), Point::mm(600.0, 50.0)]);
    assert_eq!(field_map(&currents, -10e-3, elsewhere, 1.0), None);
}
