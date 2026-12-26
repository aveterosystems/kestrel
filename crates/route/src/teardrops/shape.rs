//! The outline of one teardrop, where a straight track runs out of a pad or via.
//!
//! Ported from `findAnchorPointsOnTrack`, `computeTeardropPolygon` and `computeAnchorPoints` in KiCad's
//! `pcbnew/teardrop/teardrop_utils.cpp`.
//! Copyright (C) 2021 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.
//!
//! The corners are A and B across the track, C and E on the pad or via, and D behind its middle, in that order.
//!
//! shortcut: sides are always straight and a track too short for the length is not lent the next one, where KiCad
//! curves them and lends it when asked; upgrade when designers ask for curved teardrops.

use ecad_model::{Nm, Point, Teardrop};

use super::outline::{area, at, clip, contains, crossings};
use crate::shape::convex;

/// KiCad's `pcbIUScale.mmToIU( 0.001 )`, which keeps D just inside the far edge.
const OFFSET: f64 = 1_000.0;

/// A straight track that runs out of the pad or via: its end inside, its end outside, and its width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub inside: Point,
    pub outside: Point,
    pub width: Nm,
}

/// The pad or via on the layer of the track.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Target<'a> {
    /// Its copper: a circle round `centre` for a round one.
    pub ring: &'a [Point],
    pub centre: Point,
    pub round: bool,
    /// Its width, or the shorter side of a pad that is not round.
    pub width: Nm,
    /// How far its copper reaches from `centre`.
    pub reach: f64,
}

/// The corners of the teardrop, or `None` where KiCad makes none.
pub(crate) fn teardrop(t: &Teardrop, entry: Entry, target: &Target) -> Option<Vec<Point>> {
    let (start, length) = start_on_track(t, entry, target)?;
    if start == entry.outside {
        return None;
    }
    let way = unit(entry.outside - start);
    let half = (entry.width / 2) as f64;
    let a = at(start, way.0 * length - way.1 * half, way.1 * length + way.0 * half);
    let b = at(start, way.0 * length + way.1 * half, way.1 * length - way.0 * half);
    if !target.round && (contains(target.ring, a) || contains(target.ring, b)) {
        return None;
    }
    let d = behind(target, start, way);
    let mut corners = [a, b, Point::ZERO, d, Point::ZERO];
    let (c, e) = on_target(t, target, &corners)?;
    (corners[2], corners[4]) = (c, e);
    if target.round {
        evened(t, target, start, way, half, &mut corners);
    }
    Some(corners.to_vec())
}

/// Where the track leaves the pad or via, and how far along it the teardrop goes from there.
fn start_on_track(t: &Teardrop, entry: Entry, target: &Target) -> Option<(Point, f64)> {
    let mut wanted = (target.width as f64 * t.length_ratio).round();
    if t.max_length > 0 {
        wanted = wanted.min(t.max_length as f64);
    }
    let (start, _) = *crossings(target.ring, entry.inside, entry.outside).first()?;
    Some((start, wanted.min(start.distance(entry.outside).floor())))
}

/// D: behind the middle of the pad or via on the line of the track, and just inside its far edge.
fn behind(target: &Target, start: Point, way: (f64, f64)) -> Point {
    let radius = (target.width / 2) as f64;
    let to_centre = target.centre - start;
    let along = -(to_centre.x as f64 * way.0 + to_centre.y as f64 * way.1);
    let mut depth = along.max(radius);
    if target.round {
        let square = (to_centre.x as f64).powi(2) + (to_centre.y as f64).powi(2);
        let disc = along * along - (square - radius * radius);
        if disc >= 0.0 {
            depth = depth.min((along + disc.sqrt() - 2.0 * OFFSET).max(0.0));
        }
    } else {
        depth = depth.min((exit(target, start, way, depth) - 2.0 * OFFSET).max(0.0));
    }
    at(start, -way.0 * (depth + OFFSET), -way.1 * (depth + OFFSET))
}

/// How far into a pad that is not round the line of the track runs before it leaves the copper again.
fn exit(target: &Target, start: Point, way: (f64, f64), depth: f64) -> f64 {
    let reach = depth + 2.0 * target.reach + OFFSET;
    let far = at(start, -way.0 * reach, -way.1 * reach);
    let mut found: Vec<f64> = crossings(target.ring, start, far)
        .into_iter()
        .map(|(_, d)| d)
        .filter(|&d| d > OFFSET)
        .collect();
    found.sort_by(f64::total_cmp);
    let left = |d: f64| !contains(target.ring, at(start, -way.0 * (d + OFFSET), -way.1 * (d + OFFSET)));
    found.into_iter().find(|&d| left(d)).unwrap_or(0.0)
}

/// C and E: where the sides from A and B meet the copper of the pad or via, cut to the teardrop's width.
fn on_target(t: &Teardrop, target: &Target, corners: &[Point; 5]) -> Option<(Point, Point)> {
    let [a, b, _, d, _] = *corners;
    let preferred = (target.width as f64 * t.width_ratio).round() as Nm;
    let mut copper = target.ring.to_vec();
    let limited = t.max_width > 0 && t.max_width < preferred;
    if t.width_ratio < 1.0 || !target.round || limited {
        let half = if t.max_width > 0 {
            t.max_width.min(preferred)
        } else {
            preferred
        } / 2;
        let middle = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        copper = clip(&copper, &strip(middle, d, half as f64));
    }
    if copper.len() < 3 {
        return None;
    }
    let mut points = copper;
    points.extend([a, b]);
    let hull = convex(&mut points);
    let (c, e) = beside(&hull, a, b)?;
    let mut tried = [a, b, c, d, e];
    let first = area(&tried);
    tried.swap(2, 4);
    Some(if first > area(&tried) { (c, e) } else { (e, c) })
}

/// The box from `from` to `to`, `half` wide on each side, that the copper is cut to.
fn strip(from: Point, to: Point, half: f64) -> Vec<Point> {
    let way = unit(to - from);
    let length = from.distance(to).round();
    let side = (-way.1 * half, way.0 * half);
    vec![
        at(from, -side.0, -side.1),
        at(from, side.0, side.1),
        at(from, way.0 * length + side.0, way.1 * length + side.1),
        at(from, way.0 * length - side.0, way.1 * length - side.1),
    ]
}

/// The corners beside B and beside A on the hull, as KiCad looks for them.
fn beside(hull: &[Point], a: Point, b: Point) -> Option<(Point, Point)> {
    let n = hull.len();
    if n == 0 {
        return None;
    }
    let (mut c, mut e) = (None, None);
    let (mut found_a, mut found_b) = (None, None);
    for i in 0..n {
        let (next, before) = (hull[(i + 1) % n], hull[(i + n - 1) % n]);
        if hull[i] == a {
            e = Some(if next != b { next } else { before });
            found_a = Some(i);
        }
        if hull[i] == b {
            c = Some(if next != a { next } else { before });
            found_b = Some(i);
        }
    }
    let back = |i: Option<usize>| hull[i.map_or(n - 1, |i| (i + n - 1) % n)];
    Some((c.unwrap_or_else(|| back(found_a)), e.unwrap_or_else(|| back(found_b))))
}

/// For a track that runs into a round pad or via off its middle, C and E as far from the track on both sides.
fn evened(t: &Teardrop, target: &Target, start: Point, way: (f64, f64), half: f64, corners: &mut [Point; 5]) {
    let radius = (target.width / 2) as f64;
    let across = (-way.1, way.0);
    let offset = target.centre - start;
    let off = offset.x as f64 * across.0 + offset.y as f64 * across.1;
    if off.abs() <= radius * 0.1 || off.abs() >= radius {
        return;
    }
    let mut widest = ((target.width as f64 * t.width_ratio).round() as Nm / 2) as f64;
    if t.max_width > 0 {
        widest = widest.min((t.max_width / 2) as f64);
    }
    let even = (radius - off.abs()).min(widest);
    if even <= half {
        return;
    }
    let along = offset.x as f64 * way.0 + offset.y as f64 * way.1;
    let meet = |side: f64| {
        let origin = (
            start.x as f64 + way.0 * along + across.0 * side,
            start.y as f64 + way.1 * along + across.1 * side,
        );
        let from_centre = (origin.0 - target.centre.x as f64, origin.1 - target.centre.y as f64);
        let b = from_centre.0 * way.0 + from_centre.1 * way.1;
        let c = from_centre.0.powi(2) + from_centre.1.powi(2) - radius * radius;
        let disc = b * b - c;
        let point = |t: f64| {
            Point::new(
                (origin.0 + way.0 * t).round() as i64,
                (origin.1 + way.1 * t).round() as i64,
            )
        };
        if disc < 0.0 {
            return point(0.0);
        }
        let (near, far) = (point(-b - disc.sqrt()), point(-b + disc.sqrt()));
        if near.distance(start) < far.distance(start) {
            near
        } else {
            far
        }
    };
    corners[2] = meet(-even);
    corners[4] = meet(even);
}

fn unit(v: Point) -> (f64, f64) {
    let length = (v.x as f64).hypot(v.y as f64);
    if length == 0.0 {
        (0.0, 0.0)
    } else {
        (v.x as f64 / length, v.y as f64 / length)
    }
}

#[cfg(test)]
mod tests {
    use super::super::outline::circle;
    use super::*;
    use ecad_model::MM;

    fn via(width: Nm) -> Vec<Point> {
        circle(Point::ZERO, width as f64 / 2.0)
    }

    fn target(ring: &[Point], width: Nm) -> Target<'_> {
        Target {
            ring,
            centre: Point::ZERO,
            round: true,
            width,
            reach: width as f64 / 2.0,
        }
    }

    fn entry(width: Nm) -> Entry {
        Entry {
            inside: Point::ZERO,
            outside: Point::new(5 * MM, 0),
            width,
        }
    }

    #[test]
    fn a_track_out_of_a_via_gets_a_teardrop_as_kicad_shapes_it() {
        // A 0.8 mm via and a 0.2 mm track, with KiCad's defaults: half the width long, as wide as the via.
        let ring = via(800_000);
        let t = Teardrop::default();
        let corners = teardrop(&t, entry(200_000), &target(&ring, 800_000)).unwrap();
        let [a, b, c, d, e] = corners[..] else { panic!() };
        // A and B sit 0.4 mm along the track from the edge, a track's width apart.
        assert_eq!((a, b), (Point::new(800_000, 100_000), Point::new(800_000, -100_000)));
        // D is just behind the middle of the via.
        assert_eq!(d, Point::new(-1_000, 0));
        // C and E are on the via, either side of the track, and the outline goes round without crossing.
        assert!(c.y < 0 && e.y > 0);
        assert!((c.distance(Point::ZERO) - 400_000.0).abs() < 2.0);
        assert!(area(&corners) > 0.0);
    }

    #[test]
    fn a_track_as_wide_as_the_teardrop_would_be_gets_none_here() {
        let ring = via(800_000);
        let t = Teardrop {
            max_length: 0,
            ..Teardrop::default()
        };
        // Wholly inside, the track does not run out of the via.
        let inside = Entry {
            outside: Point::new(100_000, 0),
            ..entry(100_000)
        };
        assert!(teardrop(&t, inside, &target(&ring, 800_000)).is_none());
    }

    #[test]
    fn the_greatest_length_and_width_hold() {
        let ring = via(3 * MM);
        let t = Teardrop {
            max_length: MM / 2,
            max_width: MM,
            ..Teardrop::default()
        };
        let corners = teardrop(&t, entry(200_000), &target(&ring, 3 * MM)).unwrap();
        assert_eq!(corners[0].x, 1_500_000 + MM / 2);
        assert!(corners[2].y >= -MM / 2 - 1 && corners[4].y <= MM / 2 + 1);
    }
}
