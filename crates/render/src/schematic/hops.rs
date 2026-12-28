//! Wires that hop over those they cross without being joined to them.
//!
//! Ported from ShouldHopOver and BuildWireWithHopShape in KiCad's eeschema/sch_line.cpp.
//! Copyright (C) 2015 Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::HashSet;

use ecad_model::*;
use ecad_nets::Item;

/// What a wire is drawn as: straight lines, and an arc over each wire that it hops over.
pub fn path(sheet: &Sheet, hops: WireHops, wire: &Wire) -> Vec<ShapeKind> {
    let mut ways = crossings(sheet, hops, wire);
    let long = wire.start.distance(wire.end);
    ways.sort_by(f64::total_cmp);
    ways.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let at = |way: f64| between(wire, way / long);
    let mut path = Vec::new();
    let mut from = wire.start;
    for (n, &way) in ways.iter().enumerate() {
        // KiCad lets arcs run into each other where wires are close. These stay apart.
        let before = if n == 0 { way } else { (way - ways[n - 1]) / 2.0 };
        let after = ways.get(n + 1).map_or(long - way, |next| (next - way) / 2.0);
        let radius = before.min(after).min(hops.radius() as f64);
        let (start, end) = (at(way - radius), at(way + radius));
        path.push(ShapeKind::Line {
            start: from,
            end: start,
        });
        path.push(ShapeKind::Arc(Arc3 {
            start,
            mid: at(way) + upwards(wire, radius),
            end,
        }));
        from = end;
    }
    path.push(ShapeKind::Line {
        start: from,
        end: wire.end,
    });
    path
}

/// How far along a wire it hops over another, in no order.
fn crossings(sheet: &Sheet, hops: WireHops, wire: &Wire) -> Vec<f64> {
    if hops == WireHops::Off || wire.start.x == wire.end.x {
        return Vec::new();
    }
    let others = sheet.wires.iter().filter(|other| hops_over(wire, other));
    let ways = others.filter_map(|other| crossing(wire, other));
    let is_joined = |at: Point| sheet.junctions.iter().any(|dot| dot.at.distance(at) < 2.0);
    let long = wire.start.distance(wire.end);
    ways.filter(|way| !is_joined(between(wire, *way)))
        .map(|way| way * long)
        .collect()
}

/// `fresh` with the wires that hop another way because of what is in it, or because of what is gone or was elsewhere.
/// `was` is the sheet as it was, and `now` gives the numbers that things on it have in `sheet`.
pub fn with_crossed(
    fresh: &HashSet<Item>,
    (was, had): (&Sheet, WireHops),
    (sheet, hops): (&Sheet, WireHops),
    now: impl Fn(Item) -> Option<Item>,
) -> HashSet<Item> {
    let mut all = fresh.clone();
    let numbered = |sheet: &Sheet| (0..sheet.wires.len() as u32).map(Item::Wire);
    if had != hops {
        all.extend(numbered(sheet));
    }
    if had != hops || hops == WireHops::Off {
        return all;
    }
    let is_fresh = |item: &Item| fresh.contains(item);
    let left = numbered(was).zip(was.wires.iter());
    let left = left.filter(|(item, _)| now(*item).is_none_or(|now| is_fresh(&now)));
    let came = numbered(sheet)
        .zip(sheet.wires.iter())
        .filter(|(item, _)| is_fresh(item));
    let moved: Vec<&Wire> = left.chain(came).map(|(_, wire)| wire).collect();
    let still = numbered(sheet).zip(sheet.wires.iter());
    let crossed = still.filter(|(_, wire)| moved.iter().any(|other| crossing(wire, other).is_some()));
    all.extend(crossed.map(|(item, _)| item));
    all
}

/// Of two wires that cross, the flatter one hops.
fn hops_over(wire: &Wire, other: &Wire) -> bool {
    let slope = |wire: &Wire| {
        let by = wire.end - wire.start;
        by.y as f64 / by.x as f64
    };
    if other.start.x == other.end.x {
        return wire.start.x != wire.end.x;
    }
    let (own, others) = (slope(wire), slope(other));
    // Two wires at 45 degrees differ only in their sign.
    own.abs() < others.abs() || own.abs() == others.abs() && own < others
}

/// How far along a wire another one crosses it, from 0 to 1. `None` where one of them ends on the other.
fn crossing(wire: &Wire, other: &Wire) -> Option<f64> {
    let apart = |a: Nm, b: Nm, c: Nm, d: Nm| a.max(b) < c.min(d) || c.max(d) < a.min(b);
    let (a, b, c, d) = (wire.start, wire.end, other.start, other.end);
    if apart(a.x, b.x, c.x, d.x) || apart(a.y, b.y, c.y, d.y) {
        return None;
    }
    let turn = |p: Point, q: Point| p.x as f64 * q.y as f64 - p.y as f64 * q.x as f64;
    let (own, others) = (b - a, d - c);
    let across = turn(own, others);
    let way = turn(c - a, others) / across;
    let other_way = turn(c - a, own) / across;
    // Less than a nanometre from an end is on it. Lines side by side give no number, which is in no range.
    let inside = |way: f64, by: Point| {
        let edge = 1.0 / Point::ZERO.distance(by).max(1.0);
        way > edge && way < 1.0 - edge
    };
    (inside(way, own) && inside(other_way, others)).then_some(way)
}

fn between(wire: &Wire, way: f64) -> Point {
    let by = wire.end - wire.start;
    let part = |by: Nm| (by as f64 * way).round() as Nm;
    wire.start + Point::new(part(by.x), part(by.y))
}

/// From the wire to the top of an arc, which is above it whichever end comes first.
fn upwards(wire: &Wire, radius: f64) -> Point {
    let by = wire.end - wire.start;
    let long = Point::ZERO.distance(by).max(1.0) * if by.x < 0 { -1.0 } else { 1.0 };
    let part = |by: Nm| (by as f64 / long * radius).round() as Nm;
    Point::new(part(by.y), -part(by.x))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const MM: Nm = 1_000_000;

    fn wire([x, y, to_x, to_y]: [Nm; 4]) -> Wire {
        Wire {
            kind: WireKind::Wire,
            start: Point::new(x * MM, y * MM),
            end: Point::new(to_x * MM, to_y * MM),
            width: 0,
            style: LineStyle::Solid,
            colour: None,
            src: None,
        }
    }

    fn sheet(wires: &[[Nm; 4]], dots: &[[Nm; 2]]) -> Sheet {
        let dot = |&[x, y]: &[Nm; 2]| Junction {
            at: Point::new(x * MM, y * MM),
            diameter: 0,
            src: None,
        };
        Sheet {
            wires: Arc::new(wires.iter().copied().map(wire).collect()),
            junctions: Arc::new(dots.iter().map(dot).collect()),
            ..Sheet::default()
        }
    }

    /// The arcs of the first wire, by their ends and the tops in between.
    fn arcs(sheet: &Sheet) -> Vec<[Point; 3]> {
        let path = path(sheet, WireHops::Medium, &sheet.wires[0]);
        let arc = |piece: &ShapeKind| match piece {
            ShapeKind::Arc(arc) => Some([arc.start, arc.mid, arc.end]),
            _ => None,
        };
        path.iter().filter_map(arc).collect()
    }

    #[test]
    fn the_level_wire_hops_and_the_upright_one_does_not() {
        let crossing = sheet(&[[0, 10, 40, 10], [20, 0, 20, 20]], &[]);
        let r = WireHops::Medium.radius();
        let at = |x: Nm, y: Nm| Point::new(20 * MM + x, 10 * MM + y);
        assert_eq!(arcs(&crossing), [[at(-r, 0), at(0, -r), at(r, 0)]]);
        // Drawn from right to left, the arc still goes up.
        let back = sheet(&[[40, 10, 0, 10], [20, 0, 20, 20]], &[]);
        assert_eq!(arcs(&back), [[at(r, 0), at(0, -r), at(-r, 0)]]);
        assert!(arcs(&sheet(&[[20, 0, 20, 20], [0, 10, 40, 10]], &[])).is_empty());
        assert_eq!(path(&crossing, WireHops::Off, &crossing.wires[0]).len(), 1);
    }

    #[test]
    fn one_of_two_slanted_wires_hops() {
        let (rising, falling) = ([0, 20, 20, 0], [0, 0, 20, 20]);
        let hops = [[rising, falling], [falling, rising]].map(|two| arcs(&sheet(&two, &[])).len());
        assert_eq!(hops, [1, 0]);
    }

    #[test]
    fn what_is_joined_is_not_hopped_over() {
        let dotted = sheet(&[[0, 10, 40, 10], [20, 0, 20, 20]], &[[20, 10]]);
        assert!(arcs(&dotted).is_empty());
        for ending in [[20, 0, 20, 10], [40, 0, 40, 20], [0, 0, 0, 20], [10, 10, 30, 10]] {
            assert!(arcs(&sheet(&[[0, 10, 40, 10], ending], &[])).is_empty(), "{ending:?}");
        }
    }

    #[test]
    fn arcs_stay_apart_and_on_the_wire() {
        let close = sheet(
            &[[0, 10, 40, 10], [21, 0, 21, 20], [20, 0, 20, 20], [20, 5, 20, 15]],
            &[],
        );
        let arcs = arcs(&close);
        assert_eq!(arcs.len(), 2);
        assert!(arcs[0][2].x <= arcs[1][0].x);
    }

    #[test]
    fn a_wire_that_moves_takes_the_hops_along() {
        let was = sheet(
            &[[0, 10, 40, 10], [20, 0, 20, 20], [0, 30, 40, 30], [0, 50, 40, 50]],
            &[],
        );
        let sheet = sheet(
            &[[0, 10, 40, 10], [20, 25, 20, 40], [0, 30, 40, 30], [0, 50, 40, 50]],
            &[],
        );
        let fresh = HashSet::from([Item::Wire(1)]);
        let all = |had, hops| {
            let mut all: Vec<Item> = with_crossed(&fresh, (&was, had), (&sheet, hops), Some)
                .into_iter()
                .collect();
            all.sort_unstable();
            all
        };
        // The one it was on, itself, and the one it is on now.
        assert_eq!(all(WireHops::Medium, WireHops::Medium), [0, 1, 2].map(Item::Wire));
        assert_eq!(all(WireHops::Off, WireHops::Off), [Item::Wire(1)]);
        assert_eq!(all(WireHops::Off, WireHops::Medium), [0, 1, 2, 3].map(Item::Wire));
    }
}
