//! One face as triangles: its edges as rings in the surface's own coordinates, then filled.
//!
//! Points on an edge come from the edge alone, so both faces that share it have the same ones and no gap opens.

use std::collections::HashMap;

use glam::{DVec2, DVec3};
use i_overlay::{
    core::{
        fill_rule::FillRule,
        overlay::{IntOverlayOptions, Overlay},
        overlay_rule::OverlayRule,
    },
    i_float::int::point::IntPoint,
};
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

use crate::{
    curve::Curve,
    parse::{File, Value},
    surface::{Place, Surface},
};

type Whole = IntPoint<i32>;

/// Whole steps in one unit of a ring's coordinates, once those are scaled to about a triangle's size.
const FINE: f64 = (1 << 18) as f64;
/// Rings end up no larger than this, which leaves room for sums.
const LARGEST: f64 = (1 << 28) as f64;
/// Points inside a curved face, at most.
const INSIDE: usize = 20_000;

#[derive(Default)]
pub struct Triangles {
    pub points: Vec<(DVec3, DVec3)>,
    pub indices: Vec<u32>,
}

/// Edges already turned into points, by number.
pub type Edges = HashMap<u32, Option<Vec<DVec3>>>;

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
    if let Curve::Line(..) = curve {
        return Some(vec![a, b]);
    }
    let whole = a_id == b_id || a.distance(b) < 1e-7;
    let (lo, hi) = curve.range()?;
    let near = |p: DVec3| match &curve {
        Curve::Ellipse(f, x, y) => {
            let l = f.local(p);
            (l.y / y).atan2(l.x / x)
        }
        _ => curve.nearest(None, 0.0, |q| q.distance(p)),
    };
    let (mut from, mut to) = (near(a), near(b));
    if curve.closed() {
        let turn = hi - lo;
        if whole {
            to = from + turn;
        }
        // Splines cannot be asked for a place past their end, so those go round in two parts below.
        if forward && to <= from + 1e-9 {
            to += turn;
        } else if !forward && to >= from - 1e-9 {
            to -= if whole { 2.0 * turn } else { turn };
        }
    } else if whole {
        (from, to) = if forward { (lo, hi) } else { (hi, lo) };
    }
    let at: Vec<f64> = if matches!(curve, Curve::Spline(..)) && (from.max(to) > hi || from.min(to) < lo) {
        let turn = hi - lo;
        if to > from {
            let mut out = curve.points(from, hi, tolerance);
            out.extend(curve.points(lo, (to - turn).min(hi), tolerance).into_iter().skip(1));
            out
        } else {
            let mut out = curve.points(from, lo, tolerance);
            out.extend(curve.points(hi, (to + turn).max(lo), tolerance).into_iter().skip(1));
            out
        }
    } else {
        curve.points(from, to, tolerance)
    };
    let mut points: Vec<DVec3> = at.into_iter().map(|t| curve.at(t)).collect();
    // The corners themselves are what the neighbours share.
    let last = points.len() - 1;
    (points[0], points[last]) = (a, b);
    points.dedup_by(|p, q| p.distance(*q) < 1e-9);
    Some(points)
}

/// The points of a bound, once round, the last not the same as the first.
fn ring(file: &File, id: u32, edges: &mut Edges, tolerance: f64) -> Option<Vec<DVec3>> {
    let bound = file.any(id);
    let around = bound.get(1)?.id()?;
    let mut out: Vec<DVec3> = vec![];
    match file.name(around) {
        "POLY_LOOP" => {
            out = file
                .any(around)
                .get(1)?
                .ids()
                .map(|p| file.point(p))
                .collect::<Option<_>>()?
        }
        "VERTEX_LOOP" => {
            let vertex = file.any(file.any(around).get(1)?.id()?);
            out.push(file.point(vertex.get(1)?.id()?)?);
        }
        _ => {
            for side in file.get(around, "EDGE_LOOP")?.get(1)?.ids() {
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
        }
    }
    if !bound.get(2)?.is_true() {
        out.reverse();
    }
    Some(out)
}

/// A corner of a ring in the surface's coordinates and in space.
type Corner = (DVec2, DVec3);

fn area(ring: &[Corner]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a.0.perp_dot(b.0)).sum::<f64>() / 2.0
}

fn inside(p: DVec2, ring: &[Corner]) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .filter(|(a, b)| (a.0.y > p.y) != (b.0.y > p.y))
        .fold(false, |odd, (a, b)| {
            odd ^ (p.x < (b.0.x - a.0.x) * (p.y - a.0.y) / (b.0.y - a.0.y) + a.0.x)
        })
}

/// A ring on the surface, and how often it goes round each way before it is back.
struct Loop {
    corners: Vec<Corner>,
    turns: [i32; 2],
}

/// Follows a ring over the surface without jumping where the coordinates start again.
/// `sign` is which way round the filled side makes it go.
fn unroll(surface: &Surface, points: &[DVec3], period: [f64; 2], sign: f64) -> Option<Loop> {
    let mut places: Vec<Place> = vec![];
    for &p in points {
        places.push(surface.find(p, places.last().copied()));
    }
    let first = places.iter().position(|p| p.u.is_some())?;
    let n = points.len();
    let near = |x: f64, last: f64, period: f64| {
        if period > 0.0 {
            x + ((last - x) / period).round() * period
        } else {
            x
        }
    };
    let start = DVec2::new(places[first].u?, places[first].v);
    let mut corners = vec![(start, points[first])];
    // Where the ring passes a pole: the place in the list just after it.
    let mut poles = vec![];
    let mut last = start;
    let mut waiting: Option<(f64, DVec3)> = None;
    for k in 1..=n {
        let i = (first + k) % n;
        let v = near(places[i].v, last.y, period[1]);
        let Some(u) = places[i].u else {
            corners.push((DVec2::new(last.x, v), points[i]));
            waiting = Some((v, points[i]));
            last.y = v;
            continue;
        };
        let at = DVec2::new(near(u, last.x, period[0]), v);
        if let Some((v, p)) = waiting.take() {
            poles.push(corners.len());
            corners.push((DVec2::new(at.x, v), p));
        } else if matches!(surface, Surface::Sphere(..)) && (at.x - last.x).abs() > 0.4 * period[0] {
            // Half a turn in one step can only be a pole between two points.
            let v = std::f64::consts::FRAC_PI_2.copysign(v);
            let p = surface.at(0.0, v);
            corners.push((DVec2::new(last.x, v), p));
            poles.push(corners.len());
            corners.push((DVec2::new(at.x, v), p));
        }
        last = at;
        if k < n {
            corners.push((at, points[i]));
        }
    }
    let turn = |d: f64, p: f64| if p > 0.0 { (d / p).round() as i32 } else { 0 };
    let mut turns = [turn(last.x - start.x, period[0]), turn(last.y - start.y, period[1])];
    let mut shift = |from: usize, by: i32| {
        for c in &mut corners[from..] {
            c.0.x += by as f64 * period[0];
        }
    };
    if let (Some(&pole), true) = (poles.first(), turns[0] != 0) {
        // At a pole it may go round any number of times, so there it goes back to where it started.
        shift(pole, -turns[0]);
        turns[0] = 0;
    }
    if let [a, b, ..] = poles[..]
        && period[0] > 0.0
        && area(&corners) * sign < 1e-6
    {
        // Up and down between two poles: the filled side is the one that goes round the right way.
        let up = (corners[b - 1].0.y - corners[a].0.y).signum() as i32;
        for c in &mut corners[a..b] {
            c.0.x += (up * sign as i32) as f64 * period[0];
        }
    }
    Some(Loop { corners, turns })
}

/// Carries on the ring to `to`, with points on the way as close as the surface asks for.
fn join(surface: &Surface, ring: &mut Vec<Corner>, to: DVec2, tolerance: f64) {
    let Some(&(from, _)) = ring.last() else { return };
    let count = (to - from).abs() / surface.steps(from.min(to), from.max(to), tolerance);
    let n = count.max_element().ceil().clamp(1.0, 1000.0) as usize;
    ring.extend((1..n).map(|i| {
        let at = from + (to - from) * (i as f64 / n as f64);
        (at, surface.at(at.x, at.y))
    }));
}

/// Joins rings that go right round the surface in pairs, or to the pole when there is no other.
fn close(surface: &Surface, loops: Vec<Loop>, period: [f64; 2], sign: f64, tolerance: f64) -> Vec<Vec<Corner>> {
    let (mut open, shut): (Vec<Loop>, Vec<Loop>) = loops.into_iter().partition(|l| l.turns != [0, 0]);
    let mut out: Vec<Vec<Corner>> = shut.into_iter().map(|l| l.corners).collect();
    while let Some(a) = open.pop() {
        let way = usize::from(a.turns[0] == 0);
        let whole = |l: &Loop| {
            let mut c = l.corners.clone();
            let mut end = c[0];
            end.0[way] += l.turns[way] as f64 * period[way];
            c.push(end);
            c
        };
        let mut ring = whole(&a);
        let end = ring[ring.len() - 1].0;
        let other = open.iter().position(|b| b.turns[way] == -a.turns[way]);
        if let Some(b) = other.map(|i| open.swap_remove(i)) {
            // The other one starts from its corner nearest to where this one ends.
            let gap = |c: &Corner| {
                let d = (c.0[way] - end[way]) / period[way];
                (d - d.round()).abs()
            };
            let first = (0..b.corners.len()).min_by(|&i, &j| gap(&b.corners[i]).total_cmp(&gap(&b.corners[j])));
            let first = first.unwrap_or(0);
            let mut turned = b.corners[first..].to_vec();
            for c in &b.corners[..first] {
                let mut c = *c;
                c.0[way] += b.turns[way] as f64 * period[way];
                turned.push(c);
            }
            let mut other = whole(&Loop {
                corners: turned,
                turns: b.turns,
            });
            let mut by = DVec2::ZERO;
            by[way] = ((end[way] - other[0].0[way]) / period[way]).round() * period[way];
            other.iter_mut().for_each(|c| c.0 += by);
            // Which side of a ring that goes round is filled only shows once the two are joined.
            let both: Vec<Corner> = ring.iter().chain(&other).copied().collect();
            if area(&both) * sign < 0.0 && period[1 - way] > 0.0 {
                let up = period[1 - way] * sign * a.turns[way].signum() as f64 * if way == 0 { 1.0 } else { -1.0 };
                other.iter_mut().for_each(|c| c.0[1 - way] += up);
            }
            let start = ring[0].0;
            join(surface, &mut ring, other[0].0, tolerance);
            ring.extend(other);
            join(surface, &mut ring, start, tolerance);
        } else {
            let poles: Vec<f64> = match surface {
                Surface::Sphere(..) => vec![-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2],
                Surface::Cone(_, r, grow) if *grow != 0.0 => vec![-r / grow],
                Surface::Revolution(c, _) => c.range().map_or(vec![], |(a, b)| vec![a, b]),
                _ => vec![],
            };
            let start = ring[0].0;
            for v in poles {
                let mut to = ring.clone();
                let p = surface.at(0.0, v);
                join(surface, &mut to, DVec2::new(end.x, v), tolerance);
                to.extend([(DVec2::new(end.x, v), p), (DVec2::new(start.x, v), p)]);
                join(surface, &mut to, start, tolerance);
                if area(&to) * sign > 0.0 {
                    ring = to;
                    break;
                }
            }
        }
        out.push(ring);
    }
    // A hole can be a turn away from the ring it lies in.
    let largest = (0..out.len()).max_by(|&i, &j| area(&out[i]).abs().total_cmp(&area(&out[j]).abs()));
    if let Some(outer) = largest.map(|i| out.swap_remove(i)) {
        for hole in &mut out {
            let ways = [0, 1, 2].map(|w| if period[w.min(1)] > 0.0 { 2 } else { 0 });
            let tries = (-ways[0]..=ways[0]).flat_map(|i| (-ways[1]..=ways[1]).map(move |j| (i, j)));
            let by = tries
                .map(|(i, j)| DVec2::new(i as f64 * period[0], j as f64 * period[1]))
                .filter(|by| hole.first().is_some_and(|c| inside(c.0 + *by, &outer)))
                .min_by(|a, b| a.length().total_cmp(&b.length()));
            if let Some(by) = by {
                hole.iter_mut().for_each(|c| c.0 += by);
            }
        }
        out.insert(0, outer);
    }
    out
}

/// Adds the triangles of a face. `None` when it cannot be made sense of.
pub fn face(file: &File, id: u32, edges: &mut Edges, tolerance: f64, out: &mut Triangles) -> Option<()> {
    let v = file.any(id);
    let surface = file.surface(v.get(2)?.id()?)?;
    let forward = v.get(3)?.is_true();
    let sign = if forward { 1.0 } else { -1.0 };
    let period = surface.period();
    let rings: Option<Vec<_>> = v.get(1)?.ids().map(|b| ring(file, b, edges, tolerance)).collect();
    let mut rings = rings?;
    // A lone point says that the face has no edge at all, as on a whole ball.
    rings.retain(|r| r.len() > 1);
    let rings: Vec<Vec<Corner>> = if rings.is_empty() {
        vec![bare(&surface, tolerance)?]
    } else {
        let loops: Option<Vec<_>> = rings.iter().map(|r| unroll(&surface, r, period, sign)).collect();
        close(&surface, loops?, period, sign, tolerance)
    };
    let before = out.points.len();
    if let (Surface::Plane(f), [one]) = (&surface, &rings[..])
        && one.len() <= 4
        && one.len() > 2
        && convex(one)
    {
        let n = if forward { f.z } else { -f.z };
        out.points.extend(one.iter().map(|c| (c.1, n)));
        let first = before as u32;
        for i in 1..one.len() as u32 - 1 {
            let two = if area(one) * sign > 0.0 { [i, i + 1] } else { [i + 1, i] };
            out.indices.extend([first, first + two[0], first + two[1]]);
        }
        return Some(());
    }
    fill(&surface, &rings, tolerance, forward, out)
}

/// The whole of a surface that closes on itself.
fn bare(surface: &Surface, tolerance: f64) -> Option<Vec<Corner>> {
    let top = std::f64::consts::FRAC_PI_2;
    let turn = std::f64::consts::TAU;
    let (lo, hi) = match surface {
        Surface::Sphere(..) => (DVec2::new(0.0, -top), DVec2::new(turn, top)),
        Surface::Torus(..) => (DVec2::ZERO, DVec2::splat(turn)),
        _ => return None,
    };
    let mut ring = vec![(lo, surface.at(lo.x, lo.y))];
    for to in [DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y), lo] {
        join(surface, &mut ring, to, tolerance);
        ring.push((to, surface.at(to.x, to.y)));
    }
    ring.pop();
    Some(ring)
}

fn convex(ring: &[Corner]) -> bool {
    let n = ring.len();
    let turn = |i: usize| {
        let (a, b, c) = (ring[i].0, ring[(i + 1) % n].0, ring[(i + 2) % n].0);
        (b - a).perp_dot(c - b)
    };
    (0..n).all(|i| turn(i) > 0.0) || (0..n).all(|i| turn(i) < 0.0)
}

fn fill(surface: &Surface, rings: &[Vec<Corner>], tolerance: f64, forward: bool, out: &mut Triangles) -> Option<()> {
    let all = || rings.iter().flatten().map(|c| c.0);
    let lo = all().fold(DVec2::MAX, DVec2::min);
    let hi = all().fold(DVec2::MIN, DVec2::max);
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let flat = matches!(surface, Surface::Plane(_));
    let mut unit = surface.steps(lo, hi, tolerance);
    if flat {
        unit = DVec2::splat(((hi - lo).max_element() / 512.0).max(1e-9));
    }
    let mut count = (hi - lo) / unit;
    while !flat && count.x.max(1.0) * count.y.max(1.0) > INSIDE as f64 {
        unit *= 1.25;
        count = (hi - lo) / unit;
    }
    let fine = FINE.min(LARGEST / count.max_element().max(1e-9));
    let whole = |p: DVec2| {
        let q = (p - lo) / unit * fine;
        Whole::new(q.x.round() as i32, q.y.round() as i32)
    };
    let mut known: HashMap<(i32, i32), DVec3> = HashMap::new();
    let mut paths: Vec<Vec<Whole>> = vec![];
    for r in rings {
        let mut path: Vec<Whole> = vec![];
        for c in r {
            let p = whole(c.0);
            known.entry((p.x, p.y)).or_insert(c.1);
            if path.last() != Some(&p) {
                path.push(p);
            }
        }
        if path.len() > 2 {
            paths.push(path);
        }
    }
    // Points along a straight side matter too: on the surface that side may be bent.
    let options = IntOverlayOptions {
        preserve_input_collinear: true,
        preserve_output_collinear: true,
        ..Default::default()
    };
    let shapes =
        Overlay::from_subj_custom(&paths, options, Default::default()).overlay(OverlayRule::Subject, FillRule::EvenOdd);
    // Some faces have no width to speak of, and leaving those out is right.
    for shape in &shapes {
        let points = if flat { vec![] } else { lattice(shape, fine) };
        let mesh = if points.is_empty() {
            shape.uncheck_triangulate()
        } else {
            shape.uncheck_triangulate_with_steiner_points(&points)
        };
        let mesh = mesh.into_delaunay();
        let first = out.points.len() as u32;
        out.points.extend(mesh.points().iter().map(|p| {
            let uv = lo + DVec2::new(p.x as f64, p.y as f64) / fine * unit;
            let at = known
                .get(&(p.x, p.y))
                .copied()
                .unwrap_or_else(|| surface.at(uv.x, uv.y));
            let n = surface.normal(uv.x, uv.y);
            (at, if forward { n } else { -n })
        }));
        // The filler always goes one way round, so a face turned inside out has to be turned back.
        for t in mesh.triangle_indices::<u32>().as_chunks::<3>().0 {
            let corner = |i: u32| mesh.points()[i as usize];
            let (a, b, c) = (corner(t[0]), corner(t[1]), corner(t[2]));
            let left = (b.x - a.x) as i64 * (c.y - a.y) as i64 - (b.y - a.y) as i64 * (c.x - a.x) as i64 > 0;
            let t = if left == forward { *t } else { [t[0], t[2], t[1]] };
            out.indices.extend(t.map(|i| first + i));
        }
    }
    Some(())
}

/// Places inside a shape one step apart, and none too close to its edge.
fn lattice(shape: &[Vec<Whole>], fine: f64) -> Vec<Whole> {
    let sides: Vec<[DVec2; 2]> = shape
        .iter()
        .flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)))
        .map(|(a, b)| [a, b].map(|p| DVec2::new(p.x as f64, p.y as f64) / fine))
        .collect();
    let top = sides.iter().fold(0.0, |m: f64, s| m.max(s[0].y));
    let mut out = vec![];
    for j in 0..=top.floor() as i32 {
        // Off the whole numbers, which is where edges tend to lie.
        let y = j as f64 + 0.5;
        let near: Vec<_> = sides
            .iter()
            .filter(|s| s[0].y.min(s[1].y) < y + 0.35 && s[0].y.max(s[1].y) > y - 0.35)
            .collect();
        let mut cross: Vec<f64> = near
            .iter()
            .filter(|s| (s[0].y > y) != (s[1].y > y))
            .map(|s| s[0].x + (s[1].x - s[0].x) * (y - s[0].y) / (s[1].y - s[0].y))
            .collect();
        cross.sort_by(f64::total_cmp);
        for pair in cross.as_chunks::<2>().0 {
            for i in (pair[0] - 0.5).ceil() as i32..=(pair[1] - 0.5).floor() as i32 {
                let p = DVec2::new(i as f64 + 0.5, y);
                let clear = near.iter().all(|s| {
                    let (d, q) = (s[1] - s[0], p - s[0]);
                    (q - d * (q.dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0)).length_squared() > 0.12
                });
                if clear {
                    out.push(Whole::new((p.x * fine) as i32, (p.y * fine) as i32));
                }
            }
        }
    }
    out
}
