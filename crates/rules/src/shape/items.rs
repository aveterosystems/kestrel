//! The outlines of everything on a board, layer by layer.
//!
//! What counts as the shape of a drawing is ported from KiCad's `common/eda_shape.cpp`
//! (`makeEffectiveShapes`). Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{
    Arc3, Board, Fill, LayerId, Nm, Placement, Point, Rect, Shape, ShapeKind, Track, TrackShape, Via, Zone,
};

use super::text::{self, DrawText};
use super::{Core, Outline, Part, hole, pad};
use crate::Item;

/// How many lines stand in for a free curve.
const CURVE_STEPS: usize = 64;

/// What `item` looks like on `layer`. Empty when it is not there.
pub fn outline(item: Item, layer: LayerId, board: &Board, draw_text: DrawText) -> Outline {
    if let Some(hole) = milled(item, layer, board) {
        return hole;
    }
    match item {
        Item::Track(t) if t.layer == layer => track(t),
        Item::Via(v) => via(v, layer),
        Item::ViaHole(v) => Outline::new(vec![Part::new(Core::Point(v.at), v.drill as f64 / 2.0)]),
        Item::Pad(f, p) if p.layers.contains(layer) => Outline::new(pad(&p.on(layer), &f.place, 0)),
        // Without copper on this layer there is still a hole.
        Item::Pad(f, p) | Item::PadHole(f, p) => Outline::new(hole(p, &f.place).into_iter().collect()),
        Item::Zone(z, _) => of_zone_layer(z, layer),
        Item::Shape(s, _) if s.layer == layer => Outline::new(drawing(s, &item.placement())),
        Item::Text(t, _) if t.layer == layer => text::outline(t, item.footprint(), board, draw_text),
        Item::Track(_) | Item::Shape(..) | Item::Text(..) | Item::Footprint(_) => Outline::default(),
    }
}

/// The hole that machining leaves of a pad or via on a layer where it takes the ring away.
pub fn milled(item: Item, layer: LayerId, board: &Board) -> Option<Outline> {
    let (at, machining) = match item {
        Item::Via(v) => (v.at, &v.machining),
        Item::Pad(f, p) => (f.place.apply(p.at), &p.machining),
        _ => return None,
    };
    let width = board.milled(machining.as_deref(), layer)?;
    Some(Outline::new(vec![Part::new(Core::Point(at), width as f64 / 2.0)]))
}

pub fn track(t: &Track) -> Outline {
    let radius = t.width as f64 / 2.0;
    Outline::new(vec![match t.shape {
        TrackShape::Line { start, end } => Part::new(Core::Line(start, end), radius),
        TrackShape::Arc(arc) => Part::arc(arc, radius),
    }])
}

/// The ring of a via, or its hole on a layer where it has no ring.
pub fn via(v: &Via, layer: LayerId) -> Outline {
    let size = if v.pads.contains(layer) {
        v.size_on(layer)
    } else {
        v.drill
    };
    let passes = (v.span.0..=v.span.1).contains(&layer);
    let part = Part::new(Core::Point(v.at), size as f64 / 2.0);
    Outline::new(if passes { vec![part] } else { Vec::new() })
}

/// The filled copper of a zone, or the whole of a rule area.
pub fn of_zone_layer(z: &Zone, layer: LayerId) -> Outline {
    if z.keepout.is_some() {
        let inside = z.layers.contains(layer);
        return Outline::new(if inside {
            vec![Part::area(z.outline.clone(), 0.0)]
        } else {
            Vec::new()
        });
    }
    let fills = z.fills.iter().filter(|f| f.layer == layer);
    Outline::new(fills.map(|f| Part::area(vec![f.outline.clone()], 0.0)).collect())
}

/// A line, arc, circle, box, outline or curve. Its line style does not matter: gaps count as drawn.
pub fn drawing(s: &Shape, place: &Placement) -> Vec<Part> {
    let radius = s.width as f64 / 2.0;
    let filled = s.fill != Fill::None;
    let go = |p: Point| place.apply(p);
    match &s.kind {
        ShapeKind::Line { start, end } => vec![Part::new(Core::Line(go(*start), go(*end)), radius)],
        ShapeKind::Arc(arc) => vec![Part::arc(placed(arc, place), radius)],
        ShapeKind::Circle { centre, radius: r } if filled => {
            vec![Part::new(Core::Point(go(*centre)), *r as f64 + radius)]
        }
        ShapeKind::Circle { centre, radius: r } => vec![circle(go(*centre), *r, radius)],
        ShapeKind::Rect { a, b, radius: corner } => rounded_box(Rect::around([*a, *b]), *corner, radius, filled, place),
        ShapeKind::Polygon(rings) => {
            let rings: Vec<Vec<Point>> = rings.iter().map(|r| r.iter().map(|&p| go(p)).collect()).collect();
            match filled {
                true => vec![Part::area(rings, radius)],
                false => rings.iter().flat_map(|r| ring(r, radius)).collect(),
            }
        }
        ShapeKind::Bezier(points) => {
            let points = curve(&points.map(go));
            points
                .windows(2)
                .map(|w| Part::new(Core::Line(w[0], w[1]), radius))
                .collect()
        }
    }
}

fn placed(arc: &Arc3, place: &Placement) -> Arc3 {
    Arc3 {
        start: place.apply(arc.start),
        mid: place.apply(arc.mid),
        end: place.apply(arc.end),
    }
}

fn circle(centre: Point, radius: Nm, brush: f64) -> Part {
    if radius == 0 {
        return Part::new(Core::Point(centre), brush);
    }
    let across = Point::new(radius, 0);
    let whole = Arc3 {
        start: centre + across,
        mid: centre - across,
        end: centre + across,
    };
    Part::arc(whole, brush)
}

/// The sides of a closed ring.
fn ring(points: &[Point], brush: f64) -> Vec<Part> {
    let next = points.iter().cycle().skip(1);
    let sides = points.iter().zip(next);
    sides.map(|(&a, &b)| Part::new(Core::Line(a, b), brush)).collect()
}

/// The corners of a box, from the top left and then clockwise.
pub(super) fn corners(r: &Rect) -> [Point; 4] {
    [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)]
}

fn rounded_box(bounds: Rect, corner: Nm, brush: f64, filled: bool, place: &Placement) -> Vec<Part> {
    let size = bounds.max - bounds.min;
    let corner = corner.clamp(0, size.x.min(size.y) / 2);
    let inner = corners(&bounds.grown(-corner)).map(|p| place.apply(p));
    if filled {
        return vec![Part::area(vec![inner.to_vec()], corner as f64 + brush)];
    }
    if corner == 0 {
        return ring(&inner, brush);
    }
    let mut parts = Vec::with_capacity(8);
    let slant = corner as f64 * std::f64::consts::FRAC_1_SQRT_2;
    let slant = slant.round() as Nm;
    // Each corner has its middle, and the ways out to where it meets the sides before and after.
    let ways = [(-1, 0, 0, -1), (0, -1, 1, 0), (1, 0, 0, 1), (0, 1, -1, 0)];
    let middles = corners(&bounds.grown(-corner));
    let at = |n: usize, x: Nm, y: Nm| place.apply(middles[n % 4] + Point::new(x, y));
    for (n, (ax, ay, bx, by)) in ways.into_iter().enumerate() {
        let arc = Arc3 {
            start: at(n, ax * corner, ay * corner),
            mid: at(n, (ax + bx) * slant, (ay + by) * slant),
            end: at(n, bx * corner, by * corner),
        };
        parts.push(Part::arc(arc, brush));
        parts.push(Part::new(
            Core::Line(arc.end, at(n + 1, bx * corner, by * corner)),
            brush,
        ));
    }
    parts
}

/// Points along a cubic curve.
fn curve([a, b, c, d]: &[Point; 4]) -> Vec<Point> {
    let blend = |t: f64, a: Nm, b: Nm, c: Nm, d: Nm| {
        let u = 1.0 - t;
        let sum = u * u * u * a as f64 + 3.0 * u * u * t * b as f64 + 3.0 * u * t * t * c as f64 + t * t * t * d as f64;
        sum.round() as Nm
    };
    let point = |n: usize| {
        let t = n as f64 / CURVE_STEPS as f64;
        Point::new(blend(t, a.x, b.x, c.x, d.x), blend(t, a.y, b.y, c.y, d.y))
    };
    (0..=CURVE_STEPS).map(point).collect()
}
