//! A shape with one of its corners somewhere else, on a board or on a sheet.

use ecad_model::*;

/// Moves the corner of a shape at `from`. The point on a circle right of its centre makes it larger or smaller. `None`
/// for a shape that has no corner there.
pub(crate) fn corner_moved(kind: &ShapeKind, from: Point, to: Point) -> Option<ShapeKind> {
    let at = |p: Point| if p == from { to } else { p };
    Some(match kind {
        &ShapeKind::Line { start, end } => ShapeKind::Line {
            start: at(start),
            end: at(end),
        },
        ShapeKind::Arc(arc) => ShapeKind::Arc(stretched(*arc, from, to)),
        &ShapeKind::Circle { centre, radius } if from == centre => ShapeKind::Circle { centre: to, radius },
        &ShapeKind::Circle { centre, .. } => ShapeKind::Circle {
            centre,
            radius: centre.distance(to).round() as Nm,
        },
        &ShapeKind::Rect { a, b, radius } => {
            let corners = box_corners(a, b);
            let i = corners.iter().position(|&corner| corner == from)?;
            ShapeKind::Rect {
                a: to,
                b: corners[(i + 2) % 4],
                radius,
            }
        }
        ShapeKind::Polygon(rings) => {
            let ring = |ring: &Vec<Point>| ring.iter().map(|&p| at(p)).collect();
            ShapeKind::Polygon(rings.iter().map(ring).collect())
        }
        ShapeKind::Bezier(_) => return None,
    })
}

/// The corners of a box, in order round it.
pub(crate) fn box_corners(a: Point, b: Point) -> [Point; 4] {
    [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]
}

/// The arc with one end somewhere else, the same shape, turned and grown to fit.
fn stretched(arc: Arc3, from: Point, to: Point) -> Arc3 {
    let (start, end) = match (arc.start == from, arc.end == from) {
        (true, true) => (to, to),
        (true, false) => (to, arc.end),
        (false, true) => (arc.start, to),
        (false, false) => return arc,
    };
    let chord = |a: Point, b: Point| [(b.x - a.x) as f64, (b.y - a.y) as f64];
    let ([ux, uy], [vx, vy]) = (chord(arc.start, arc.end), chord(start, end));
    let long = ux * ux + uy * uy;
    if long == 0.0 {
        return Arc3 {
            start,
            mid: arc.mid,
            end,
        };
    }
    // The middle in terms of the old chord, put back in terms of the new one.
    let [mx, my] = chord(arc.start, arc.mid);
    let (along, across) = ((mx * ux + my * uy) / long, (my * ux - mx * uy) / long);
    let mid = Point::new(
        start.x + (along * vx - across * vy).round() as Nm,
        start.y + (along * vy + across * vx).round() as Nm,
    );
    Arc3 { start, mid, end }
}
