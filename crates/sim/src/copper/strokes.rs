//! Lines and arcs drawn with a round pen.

use std::f64::consts::PI;

use ecad_model::{Arc3, Nm, Point};

use super::Outlines;
use super::curves::{CURVE, at, circle, steps};

/// A straight stroke with round ends.
pub(crate) fn capsule(a: Point, b: Point, width: f64) -> Vec<Point> {
    let r = width / 2.0;
    if a == b {
        return circle(a, r);
    }
    let dir = ((b.y - a.y) as f64).atan2((b.x - a.x) as f64);
    let mut out = Vec::new();
    half_turn(&mut out, (b.x as f64, b.y as f64), r, dir - PI / 2.0);
    half_turn(&mut out, (a.x as f64, a.y as f64), r, dir + PI / 2.0);
    out
}

pub(super) fn arc_stroke(arc: &Arc3, width: f64, out: &mut Outlines) {
    let r = width / 2.0;
    let sweep = arc.sweep().filter(|s| s.radius > r * 1.01);
    let Some(s) = sweep else {
        let pts = arc.flatten(CURVE as Nm);
        out.extend(pts.windows(2).map(|w| capsule(w[0], w[1], width)));
        return;
    };
    // Arcs over half a turn are cut in two so that no outline can overlap itself.
    let parts = if s.by.abs() > PI { 2 } else { 1 };
    for part in 0..parts {
        let by = s.by / parts as f64;
        let from = s.from + by * part as f64;
        let n = steps(s.radius + r, by);
        let turn = by / n as f64;
        let fix = (turn / turn.sin()).sqrt();
        let along = |i: usize, radius: f64| {
            // The ends stay true so that the caps meet the sides.
            let radius = if i == 0 || i == n { radius } else { radius * fix };
            let (sin, cos) = (from + turn * i as f64).sin_cos();
            at(s.cx + radius * cos, s.cy + radius * sin)
        };
        let mut ring: Vec<Point> = (0..=n).map(|i| along(i, s.radius + r)).collect();
        ring.extend((0..=n).rev().map(|i| along(i, s.radius - r)));
        out.push(ring);
        for a in [from, from + by] {
            out.push(circle(at(s.cx + s.radius * a.cos(), s.cy + s.radius * a.sin()), r));
        }
    }
}

pub(super) fn stroke(points: &[Point], closed: bool, width: f64, out: &mut Outlines) {
    if width <= 0.0 {
        return;
    }
    out.extend(points.windows(2).map(|w| capsule(w[0], w[1], width)));
    if let (true, [first, .., last]) = (closed, points) {
        out.push(capsule(*last, *first, width));
    }
}

fn half_turn(out: &mut Vec<Point>, c: (f64, f64), r: f64, from: f64) {
    let n = steps(r, PI);
    let turn = PI / n as f64;
    for i in 0..=n {
        let (s, k) = (from + turn * i as f64).sin_cos();
        // The ends stay true so that the sides are exact, and the rest bulges to keep the area.
        let r = if i == 0 || i == n {
            r
        } else {
            r * (turn / turn.sin()).sqrt()
        };
        out.push(at(c.0 + r * k, c.1 + r * s));
    }
}
