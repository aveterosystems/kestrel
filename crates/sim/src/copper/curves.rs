//! Circles, rounded corners and curves as outlines.

use std::f64::consts::{PI, TAU};

use ecad_model::{Nm, Point};

/// How far a drawn curve may stray from the true one. Circles keep their exact area.
pub(super) const CURVE: f64 = 2000.0;

/// The nearest whole nanometre.
pub(super) fn at(x: f64, y: f64) -> Point {
    Point::new(x.round() as Nm, y.round() as Nm)
}

/// How many straight pieces a turn of `sweep` radians needs.
pub(super) fn steps(radius: f64, sweep: f64) -> usize {
    let step = 2.0 * (1.0 - (CURVE / radius).min(1.0)).acos();
    ((sweep.abs() / step).ceil() as usize)
        .max((sweep.abs() / (PI / 4.0)).ceil() as usize)
        .max(1)
}

pub(crate) fn circle(c: Point, radius: f64) -> Vec<Point> {
    let n = steps(radius, TAU);
    let turn = TAU / n as f64;
    // The polygon with the same area as the circle, so sheet and contact areas are not biased.
    let r = radius * (turn / turn.sin()).sqrt();
    (0..n)
        .map(|i| {
            let (s, k) = (turn * i as f64).sin_cos();
            at(c.x as f64 + r * k, c.y as f64 + r * s)
        })
        .collect()
}

pub(crate) fn bezier(p: &[Point; 4]) -> Vec<Point> {
    let one = |i: i32| {
        let t = i as f64 / 32.0;
        let u = 1.0 - t;
        let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let sum = |f: fn(&Point) -> Nm| (0..4).map(|j| k[j] * f(&p[j]) as f64).sum::<f64>();
        at(sum(|p| p.x), sum(|p| p.y))
    };
    (0..=32).map(one).collect()
}

pub(crate) fn rounded_box(a: Point, b: Point, radius: Nm) -> Vec<Point> {
    let c = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    let size = ((b.x - a.x).abs() as f64, (b.y - a.y).abs() as f64);
    rounded(size, [radius as f64; 4], [false; 4])
        .into_iter()
        .map(|p| p + c)
        .collect()
}

/// A box about the origin whose corners are rounded by `r`, or cut straight where `cut` says so.
/// Corners run clockwise from the top left.
pub(super) fn rounded(size: (f64, f64), r: [f64; 4], cut: [bool; 4]) -> Vec<Point> {
    let (hx, hy) = (size.0 / 2.0, size.1 / 2.0);
    let mut out = Vec::new();
    for (i, (sx, sy)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let r = r[i].min(hx).min(hy);
        let c = (sx * (hx - r), sy * (hy - r));
        let from = PI + i as f64 * PI / 2.0;
        let n = if cut[i] { 1 } else { steps(r.max(1.0), PI / 2.0) };
        if r <= 0.0 {
            out.push(at(sx * hx, sy * hy));
            continue;
        }
        for k in 0..=n {
            let (s, co) = (from + PI / 2.0 * k as f64 / n as f64).sin_cos();
            out.push(at(c.0 + r * co, c.1 + r * s));
        }
    }
    out.dedup();
    out
}
