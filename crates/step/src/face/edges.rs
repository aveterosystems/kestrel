//! Edges as points in space, and the rings they make around a face.

use std::collections::HashMap;

use glam::DVec3;

use crate::curve::Curve;
use crate::file::{File, Value};

/// Edges already turned into points, by number.
pub type Edges = HashMap<u32, Option<Vec<DVec3>>>;

/// The points of a bound, once round, the last not the same as the first.
pub(super) fn ring(file: &File, id: u32, edges: &mut Edges, tolerance: f64) -> Option<Vec<DVec3>> {
    let bound = file.any(id);
    let around = bound.get(1)?.id()?;
    let mut out = match file.name(around) {
        "POLY_LOOP" => {
            let corners = file.any(around);
            corners.get(1)?.ids().map(|p| file.point(p)).collect::<Option<_>>()?
        }
        "VERTEX_LOOP" => {
            let vertex = file.any(file.any(around).get(1)?.id()?);
            vec![file.point(vertex.get(1)?.id()?)?]
        }
        _ => edge_loop(file, around, edges, tolerance)?,
    };
    if !bound.get(2)?.is_true() {
        out.reverse();
    }
    Some(out)
}

fn edge_loop(file: &File, id: u32, edges: &mut Edges, tolerance: f64) -> Option<Vec<DVec3>> {
    let mut out = vec![];
    for side in file.get(id, "EDGE_LOOP")?.get(1)?.ids() {
        let side = file.get(side, "ORIENTED_EDGE")?;
        let id = side.get(3)?.id()?;
        let points = edges.entry(id).or_insert_with(|| edge(file, id, tolerance)).as_ref()?;
        let keep = points.len() - 1;
        if side.get(4)?.is_true() {
            out.extend(&points[..keep]);
        } else {
            out.extend(points[1..].iter().rev());
        }
    }
    Some(out)
}

/// The points of an edge from its start to its end.
fn edge(file: &File, id: u32, tolerance: f64) -> Option<Vec<DVec3>> {
    let v = file.get(id, "EDGE_CURVE")?;
    let end = |i: usize| {
        let vertex: &Value = v.get(i)?;
        let place = file.get(vertex.id()?, "VERTEX_POINT")?;
        Some((vertex.id()?, file.point(place.get(1)?.id()?)?))
    };
    let ((a_id, a), (b_id, b)) = (end(1)?, end(2)?);
    let forward = v.get(4)?.is_true();
    let Some(curve) = file.curve(v.get(3)?.id()?) else {
        // Better a straight side than none.
        return Some(vec![a, b]);
    };
    // A line has no range.
    let Some(range) = curve.range() else {
        return Some(vec![a, b]);
    };
    let whole = a_id == b_id || a.distance(b) < 1e-7;
    let (from, to) = part(&curve, range, [a, b], forward, whole);
    let places = places(&curve, range, from, to, tolerance);
    let mut points: Vec<DVec3> = places.into_iter().map(|t| curve.at(t)).collect();
    // The corners themselves are what the neighbours share.
    let last = points.len() - 1;
    (points[0], points[last]) = (a, b);
    points.dedup_by(|p, q| p.distance(*q) < 1e-9);
    Some(points)
}

/// Which part of the curve runs between two points, or all of it when `whole`.
fn part(curve: &Curve, (lo, hi): (f64, f64), ends: [DVec3; 2], forward: bool, whole: bool) -> (f64, f64) {
    let near = |p: DVec3| match curve {
        Curve::Ellipse(frame, x, y) => {
            let l = frame.local(p);
            (l.y / y).atan2(l.x / x)
        }
        _ => curve.nearest(None, 0.0, |q| q.distance(p)),
    };
    let [from, mut to] = ends.map(near);
    if curve.closed() {
        let turn = hi - lo;
        if whole {
            to = from + turn;
        }
        if forward && to <= from + 1e-9 {
            to += turn;
        } else if !forward && to >= from - 1e-9 {
            to -= if whole { 2.0 * turn } else { turn };
        }
    } else if whole {
        return if forward { (lo, hi) } else { (hi, lo) };
    }
    (from, to)
}

/// Splines cannot be asked for a place past their end, so those go round in two parts.
fn places(curve: &Curve, (lo, hi): (f64, f64), from: f64, to: f64, tolerance: f64) -> Vec<f64> {
    let past = from.max(to) > hi || from.min(to) < lo;
    if !(matches!(curve, Curve::Spline(..)) && past) {
        return curve.points(from, to, tolerance);
    }
    let turn = hi - lo;
    let (mut out, rest) = if to > from {
        let first = curve.points(from, hi, tolerance);
        (first, curve.points(lo, (to - turn).min(hi), tolerance))
    } else {
        let first = curve.points(from, lo, tolerance);
        (first, curve.points(hi, (to + turn).max(lo), tolerance))
    };
    out.extend(rest.into_iter().skip(1));
    out
}
