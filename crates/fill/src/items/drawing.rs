//! Drawn lines, arcs, circles, boxes and outlines.
//!
//! Ported from `EDA_SHAPE::TransformShapeToPolygon` in KiCad's `common/eda_shape.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Arc3, Fill, Nm, Placement, Point, Rect, Shape, ShapeKind};

use crate::outline::{BoxShape, Ring, TOLERANCE, arc_stroke, circle, circle_inside, grown_box, line_stroke};
use crate::region::{Corner, Region, turned_out};

/// How far a line that stands in for a curve may be from it. Checks let half a micrometre pass, and copper keeps its
/// distance from these lines to the last nanometre.
pub(crate) const CURVE: Nm = 400;

/// The drawing grown by `grow`. `thin` leaves out the width of its line, as for the board's edge.
///
/// Holes turn the other way from outlines, so the rings of several drawings may be mixed.
pub(crate) fn drawing_outline(shape: &Shape, place: &Placement, grow: Nm, thin: bool) -> Vec<Ring> {
    let radius = if thin { grow } else { shape.width / 2 + grow };
    let solid = shape.fill != Fill::None;
    let on_board = |p: Point| place.apply(p);
    match &shape.kind {
        ShapeKind::Line { start, end } => strokes(&[on_board(*start), on_board(*end)], false, radius),
        ShapeKind::Arc(arc) => {
            let [start, mid, end] = [arc.start, arc.mid, arc.end].map(on_board);
            turned_out([arc_stroke(&Arc3 { start, mid, end }, radius as f64)])
        }
        ShapeKind::Circle { centre, radius: middle } => ring(on_board(*centre), *middle, radius, solid),
        ShapeKind::Rect { a, b, radius: corner } => {
            let rounded = match solid {
                true => rounded_box(*a, *b, *corner, radius),
                false => box_line(Rect::around([*a, *b]), *corner),
            };
            let placed: Ring = rounded.into_iter().map(on_board).collect();
            let sharp = placed_box(*a, *b, place);
            match solid {
                true if *corner > 0 => turned_out([placed]),
                true => [strokes(&sharp, true, radius), turned_out([sharp])].concat(),
                false => strokes(&placed, true, radius),
            }
        }
        ShapeKind::Polygon(rings) => {
            let outside: Ring = rings.iter().take(1).flatten().map(|&p| on_board(p)).collect();
            match solid {
                true => filled(&outside, radius),
                false => strokes(&outside, true, radius),
            }
        }
        ShapeKind::Bezier(points) => strokes(&flat_curve(points.map(on_board)), false, radius),
    }
}

/// A round line along some points, each piece on its own.
fn strokes(points: &[Point], closed: bool, radius: Nm) -> Vec<Ring> {
    let back = points.last().zip(points.first()).filter(|_| closed);
    let sides = points
        .windows(2)
        .map(|w| (w[0], w[1]))
        .chain(back.map(|(&a, &b)| (a, b)));
    turned_out(sides.map(|(a, b)| line_stroke(a, b, radius as f64, 0)))
}

fn filled(outline: &Ring, radius: Nm) -> Vec<Ring> {
    let mut inside = Region::union(std::slice::from_ref(outline));
    if radius > 0 {
        inside = inside.grown(radius + TOLERANCE, Corner::Round, TOLERANCE);
    }
    inside.rings
}

/// A circle drawn with a pen of `radius` on each side of its line.
fn ring(centre: Point, middle: Nm, radius: Nm, solid: bool) -> Vec<Ring> {
    let mut rings = turned_out([circle(centre, (middle + radius) as f64, 0)]);
    if !solid && middle > radius {
        let mut hole = turned_out([circle_inside(centre, (middle - radius) as f64)]);
        hole.iter_mut().for_each(|h| h.reverse());
        rings.append(&mut hole);
    }
    rings
}

/// The line round a box with round corners.
pub(crate) fn box_line(area: Rect, radius: Nm) -> Ring {
    let Rect { min, max } = area;
    let radius = radius.min((max.x - min.x) / 2).min((max.y - min.y) / 2);
    let corner = |x: Nm, y: Nm, from: f64| {
        let centre = Point::new(
            if x == min.x { x + radius } else { x - radius },
            if y == min.y { y + radius } else { y - radius },
        );
        let at = |angle| centre + Point::new(radius, 0).rotated(angle);
        let arc = Arc3 {
            start: at(from),
            mid: at(from - 45.0),
            end: at(from - 90.0),
        };
        if radius > 0 { arc.flatten(CURVE) } else { vec![centre] }
    };
    // Clockwise from the top left, and angles go the other way round.
    let corners = [
        corner(min.x, min.y, 180.0),
        corner(max.x, min.y, 90.0),
        corner(max.x, max.y, 0.0),
        corner(min.x, max.y, -90.0),
    ];
    corners.concat()
}

fn placed_box(a: Point, b: Point, place: &Placement) -> Ring {
    let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
    corners.map(|p| place.apply(p)).to_vec()
}

fn rounded_box(a: Point, b: Point, radius: Nm, grow: Nm) -> Ring {
    let shape = BoxShape {
        size: ((b.x - a.x).abs(), (b.y - a.y).abs()),
        radius,
        cuts: [0; 4],
    };
    let middle = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    grown_box(&shape, grow).into_iter().map(|p| p + middle).collect()
}

/// A Bézier curve as straight lines that keep to it.
pub(crate) fn flat_curve(points: [Point; 4]) -> Ring {
    let [a, b, c, d] = points.map(|p| (p.x as f64, p.y as f64));
    let bend = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| (p.0 - 2.0 * q.0 + r.0).hypot(p.1 - 2.0 * q.1 + r.1);
    // The most a curve of degree three strays from its chord, over the square of the steps.
    let stray = 0.75 * bend(a, b, c).max(bend(b, c, d));
    let count = (stray / TOLERANCE as f64).sqrt().ceil().clamp(1.0, 1000.0) as usize;
    let at = |n: usize| {
        let t = n as f64 / count as f64;
        let s = 1.0 - t;
        let weights = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
        let sum = |of: fn((f64, f64)) -> f64| [a, b, c, d].into_iter().zip(weights).map(|(p, w)| of(p) * w).sum();
        crate::outline::point(sum(|p| p.0), sum(|p| p.1))
    };
    (0..=count).map(at).collect()
}
