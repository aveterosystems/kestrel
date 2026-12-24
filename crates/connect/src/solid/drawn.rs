//! Tracks and drawn shapes as solids.

use ecad_model::*;

use super::{Solid, Stroke};

/// How far a curve without a formula of its own may stray from the real one.
const TOLERANCE: Nm = 1000;

pub(crate) fn track(track: &Track) -> Solid {
    let radius = track.width as f64 / 2.0;
    match &track.shape {
        TrackShape::Line { start, end } => Solid::line(*start, *end, radius),
        TrackShape::Arc(arc) => Solid::stroke(Stroke::arc(arc), radius),
    }
}

/// The copper of a drawn shape after `place` has moved it.
// shortcut: a hatched shape counts as its outline alone, add its lines if boards turn up that rely on them.
pub(crate) fn shape(shape: &Shape, place: &Placement, out: &mut Vec<Solid>) {
    let radius = shape.width as f64 / 2.0;
    let filled = shape.fill == Fill::Solid;
    let go = |p: Point| place.apply(p);
    let arc = |a: Arc3| {
        Stroke::arc(&Arc3 {
            start: go(a.start),
            mid: go(a.mid),
            end: go(a.end),
        })
    };
    match &shape.kind {
        ShapeKind::Line { start, end } => out.push(Solid::line(go(*start), go(*end), radius)),
        ShapeKind::Arc(a) => out.push(Solid::stroke(arc(*a), radius)),
        ShapeKind::Circle { centre, radius: r } if filled => out.push(Solid::disc(go(*centre), *r as f64 + radius)),
        ShapeKind::Circle { centre, radius: r } => {
            let side = Point::new(*r, 0);
            let round = Arc3 {
                start: *centre + side,
                mid: *centre - side,
                end: *centre + side,
            };
            out.push(Solid::stroke(arc(round), radius));
        }
        ShapeKind::Rect { a, b, radius: corner } => {
            let area = Rect::around([*a, *b]);
            let corner = (*corner).clamp(0, (area.max.x - area.min.x).min(area.max.y - area.min.y) / 2);
            // The box within the rounded corners.
            let ring = corners(
                area.min + Point::new(corner, corner),
                area.max - Point::new(corner, corner),
            );
            if filled {
                out.push(Solid::area(vec![ring.map(go).to_vec()], corner as f64 + radius));
            } else {
                rounded_outline(ring, corner).into_iter().for_each(|side| match side {
                    Side::Line(a, b) => out.push(Solid::line(go(a), go(b), radius)),
                    Side::Arc(a) => out.push(Solid::stroke(arc(a), radius)),
                });
            }
        }
        ShapeKind::Polygon(rings) => {
            let rings: Polygon = rings.iter().map(|r| r.iter().copied().map(go).collect()).collect();
            if filled {
                out.push(Solid::area(rings, radius));
            } else {
                let sides = rings.iter().flat_map(|r| super::edges(r));
                out.extend(sides.map(|(a, b)| Solid::line(a, b, radius)));
            }
        }
        ShapeKind::Bezier(points) => {
            let curve = bezier(points.map(go));
            out.extend(curve.windows(2).map(|w| Solid::line(w[0], w[1], radius)));
        }
    }
}

/// The corners of a box, clockwise from the top left.
pub(super) fn corners(min: Point, max: Point) -> [Point; 4] {
    [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
}

enum Side {
    Line(Point, Point),
    Arc(Arc3),
}

/// The line round a box that is `corner` larger than `inner`, with corners that round.
fn rounded_outline(inner: [Point; 4], corner: Nm) -> Vec<Side> {
    let out = [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(x, y)| Point::new(x * corner, y * corner));
    let slant = (corner as f64 * 0.5f64.sqrt()).round() as Nm;
    let mut sides = Vec::with_capacity(8);
    for i in 0..4 {
        let (this, next) = (inner[i], inner[(i + 1) % 4]);
        sides.push(Side::Line(this + out[i], next + out[i]));
        if corner > 0 {
            let away = [(1, -1), (1, 1), (-1, 1), (-1, -1)][i];
            sides.push(Side::Arc(Arc3 {
                start: next + out[i],
                mid: next + Point::new(away.0 * slant, away.1 * slant),
                end: next + out[(i + 1) % 4],
            }));
        }
    }
    sides
}

fn bezier([a, b, c, d]: [Point; 4]) -> Vec<Point> {
    let reach = a.distance(b) + b.distance(c) + c.distance(d);
    let count = ((reach / TOLERANCE as f64).sqrt().ceil() as usize).clamp(4, 200);
    let on = |t: f64, axis: fn(Point) -> Nm| {
        let u = 1.0 - t;
        let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let sum: f64 = weights.iter().zip([a, b, c, d]).map(|(w, p)| w * axis(p) as f64).sum();
        sum.round() as Nm
    };
    (0..=count)
        .map(|i| i as f64 / count as f64)
        .map(|t| Point::new(on(t, |p| p.x), on(t, |p| p.y)))
        .collect()
}
