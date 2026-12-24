//! Drawn lines, arcs, boxes and polygons as ink.

use ecad_model::{Arc3, Fill, LineStyle, Nm, Placement, Point, Polygon, Rect, Shape, ShapeKind};

use super::aperture::{Aperture, Disc};
use super::areas::TOLERANCE;
use super::dashes::Path;
use super::hatch;
use super::{Ink, pads};

pub(crate) fn inks(shape: &Shape, place: &Placement) -> Vec<Ink> {
    let mut out = vec![];
    if !fill(shape, place, &mut out) {
        for path in edge(shape, place) {
            path.draw(shape.width, shape.style, &mut out);
        }
    }
    out
}

/// Draws the inside of a shape, and says whether that took its edge along.
fn fill(shape: &Shape, place: &Placement, out: &mut Vec<Ink>) -> bool {
    let solid = shape.fill == Fill::Solid;
    // A solid line around a solid area is one shape with it, so there is no seam to go wrong.
    let joined = if solid && shape.style == LineStyle::Solid {
        shape.width
    } else {
        0
    };
    let (aperture, at) = match &shape.kind {
        _ if shape.fill == Fill::None => return false,
        ShapeKind::Line { .. } | ShapeKind::Arc(_) | ShapeKind::Bezier(_) => return false,
        ShapeKind::Polygon(rings) => {
            let rings = placed(rings, place);
            if solid {
                out.push(Ink::Region(rings));
            } else {
                out.extend(hatch::lines(&rings, shape.fill, shape.width));
            }
            return solid && shape.width == 0;
        }
        ShapeKind::Circle { centre, radius } => (Aperture::circle(2 * radius + joined), *centre),
        ShapeKind::Rect { a, b, radius } => {
            let bounds = Rect::around([*a, *b]);
            let size = bounds.max - bounds.min;
            let discs = pads::rounded((size.x, size.y), *radius).into_iter().map(|d| Disc {
                width: d.width + joined,
                ..d
            });
            let middle = bounds.min + Point::new(size.x / 2, size.y / 2);
            (Aperture::hull(discs, place.angle), middle)
        }
    };
    let at = place.apply(at);
    if solid {
        out.push(Ink::Flash { aperture, at });
    } else {
        let mut rings = aperture.outline().concat();
        rings.iter_mut().flatten().for_each(|p| *p = *p + at);
        out.extend(hatch::lines(&rings, shape.fill, shape.width));
    }
    solid && (joined > 0 || shape.width == 0)
}

fn edge(shape: &Shape, place: &Placement) -> Vec<Path> {
    let go = |p: Point| place.apply(p);
    match &shape.kind {
        ShapeKind::Line { start, end } => vec![Path::Line(go(*start), go(*end))],
        ShapeKind::Arc(a) => vec![Path::Arc(turned(a, place))],
        ShapeKind::Bezier(points) => {
            let points = bezier(&points.map(go));
            points.windows(2).map(|w| Path::Line(w[0], w[1])).collect()
        }
        ShapeKind::Circle { centre, radius } => vec![Path::Arc(circle(go(*centre), *radius))],
        ShapeKind::Rect { a, b, radius } => box_edge(&Rect::around([*a, *b]), *radius, place),
        ShapeKind::Polygon(rings) => {
            let rings = placed(rings, place);
            let sides = rings.iter().flat_map(|r| edges(r));
            sides.map(|(a, b)| Path::Line(a, b)).collect()
        }
    }
}

fn placed(rings: &Polygon, place: &Placement) -> Polygon {
    let ring = |r: &Vec<Point>| r.iter().map(|&p| place.apply(p)).collect();
    rings.iter().map(ring).collect()
}

fn turned(arc: &Arc3, place: &Placement) -> Arc3 {
    Arc3 {
        start: place.apply(arc.start),
        mid: place.apply(arc.mid),
        end: place.apply(arc.end),
    }
}

pub(crate) fn circle(centre: Point, radius: Nm) -> Arc3 {
    let off = Point::new(radius, 0);
    Arc3 {
        start: centre + off,
        mid: centre - off,
        end: centre + off,
    }
}

/// Consecutive pairs of a ring, the closing one included.
pub(crate) fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

/// The four sides of a box and its round corners.
fn box_edge(bounds: &Rect, radius: Nm, place: &Placement) -> Vec<Path> {
    let go = |p: Point| place.apply(p);
    let (min, max) = (bounds.min, bounds.max);
    let radius = radius.clamp(0, (max.x - min.x).min(max.y - min.y) / 2);
    let corners = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    if radius == 0 {
        return edges(&corners).map(|(a, b)| Path::Line(go(a), go(b))).collect();
    }
    // How far the middle of a round corner is from its two sides.
    let slant = (radius as f64 * (1.0 - 0.5f64.sqrt())).round() as Nm;
    // For each corner, which way its two sides lead.
    let ways = [
        ((0, 1), (1, 0)),
        ((-1, 0), (0, 1)),
        ((0, -1), (-1, 0)),
        ((1, 0), (0, -1)),
    ];
    let mut out = vec![];
    let mut last = go(Point::new(min.x, max.y - radius));
    for (corner, (before, after)) in corners.into_iter().zip(ways) {
        let along = |way: (Nm, Nm), by: Nm| Point::new(way.0 * by, way.1 * by);
        let start = go(corner + along(before, radius));
        let end = go(corner + along(after, radius));
        let mid = go(corner + along(before, slant) + along(after, slant));
        out.push(Path::Line(last, start));
        out.push(Path::Arc(Arc3 { start, mid, end }));
        last = end;
    }
    out
}

/// Points on a cubic curve, close enough to pass for the real thing.
fn bezier([a, b, c, d]: &[Point; 4]) -> Vec<Point> {
    let reach = a.distance(*b) + b.distance(*c) + c.distance(*d);
    let n = ((reach / TOLERANCE as f64).sqrt().ceil() as usize).clamp(4, 200);
    let at = |t: f64| {
        let u = 1.0 - t;
        let share = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let mix = |v: [Nm; 4]| v.iter().zip(share).map(|(&v, s)| v as f64 * s).sum::<f64>().round() as Nm;
        Point::new(mix([a.x, b.x, c.x, d.x]), mix([a.y, b.y, c.y, d.y]))
    };
    (0..=n).map(|i| at(i as f64 / n as f64)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{LayerId, MM, NetId};

    fn shape(kind: ShapeKind, width: Nm, fill: Fill) -> Shape {
        Shape {
            kind,
            width,
            style: LineStyle::Solid,
            fill,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        }
    }

    #[test]
    fn a_filled_box_takes_its_edge_along_and_a_dashed_one_does_not() {
        let kind = ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(2.0, 1.0),
            radius: 0,
        };
        let mut s = shape(kind, MM / 10, Fill::Solid);
        assert_eq!(inks(&s, &Placement::default()).len(), 1);
        s.style = LineStyle::Dash;
        assert!(inks(&s, &Placement::default()).len() > 4);
        s.fill = Fill::None;
        s.style = LineStyle::Solid;
        assert_eq!(inks(&s, &Placement::default()).len(), 4);
    }

    #[test]
    fn the_edge_of_a_round_box_is_closed() {
        let kind = ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(4.0, 2.0),
            radius: MM / 2,
        };
        let inks = inks(&shape(kind, 1000, Fill::None), &Placement::default());
        let ends: Vec<_> = inks
            .iter()
            .map(|i| match i {
                Ink::Line { start, end, .. } => (*start, *end),
                Ink::Arc { arc, .. } => (arc.start, arc.end),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(ends.len(), 8);
        assert!((0..8).all(|i| ends[i].1 == ends[(i + 1) % 8].0));
    }
}
