//! Drawn shapes, with their fill.

use ecad_model::*;

use super::{
    Solid, TOLERANCE, corners, edges, hatch_lines,
    strokes::{self, Path},
};

/// Adds what a drawn shape covers: its line, and its fill.
pub(crate) fn shape(s: &Shape, place: &Placement, out: &mut Vec<Solid>) {
    let (paths, area) = parts(&s.kind, place);
    let filled = matches!(s.fill, Fill::Solid) && area.is_some();
    // With neither a stroke nor a fill there would be nothing to see, so it gets a hairline.
    if s.width > 0 || !filled {
        paths.iter().for_each(|p| strokes::draw(p, s.style, s.width, out));
    }
    let Some(area) = area else { return };
    // Which hatching goes which way is as in KiCad: EDA_SHAPE::GetHatchLineWidth and GetHatchLineSpacing.
    let slopes: &[i64] = match s.fill {
        Fill::None => return,
        Fill::Solid => return out.push(area),
        Fill::Hatch => &[-1],
        Fill::ReverseHatch => &[1],
        _ => &[1, -1],
    };
    let r = s.width as f64 / 2.0;
    let lines = hatch_lines(&area.outline(TOLERANCE), slopes, s.width.max(1) * 10);
    out.extend(lines.into_iter().map(|(a, b)| Solid::Line { a, b, r }));
}

/// The path a shape is drawn along, and what it encloses.
fn parts(kind: &ShapeKind, place: &Placement) -> (Vec<Path>, Option<Solid>) {
    let go = |p: Point| place.apply(p);
    match kind {
        ShapeKind::Line { start, end } => (vec![Path::Line(go(*start), go(*end))], None),
        ShapeKind::Arc(a) => {
            let arc = Arc3 {
                start: go(a.start),
                mid: go(a.mid),
                end: go(a.end),
            };
            (vec![Path::Arc(arc)], None)
        }
        ShapeKind::Circle { centre, radius } => {
            let (c, off) = (go(*centre), Point::new(*radius, 0));
            let around = Arc3 {
                start: c + off,
                mid: c - off,
                end: c + off,
            };
            (vec![Path::Arc(around)], Some(Solid::disc(c, *radius as f64)))
        }
        ShapeKind::Rect { a, b, radius } => rect(Rect::around([*a, *b]), *radius, place),
        ShapeKind::Polygon(rings) => {
            let rings: Polygon = rings.iter().map(|r| r.iter().map(|&p| go(p)).collect()).collect();
            (rings.iter().flat_map(|r| ring(r)).collect(), Some(Solid::Poly(rings)))
        }
        ShapeKind::Bezier(points) => {
            let points = strokes::bezier(&points.map(go));
            (points.windows(2).map(|w| Path::Line(w[0], w[1])).collect(), None)
        }
    }
}

fn ring(points: &[Point]) -> Vec<Path> {
    edges(points).map(|(a, b)| Path::Line(a, b)).collect()
}

fn rect(bounds: Rect, radius: Nm, place: &Placement) -> (Vec<Path>, Option<Solid>) {
    let (min, size) = (bounds.min, bounds.max - bounds.min);
    let radius = radius.clamp(0, size.x.min(size.y) / 2);
    let area = Solid::Box {
        c: place.apply(Point::new(min.x + size.x / 2, min.y + size.y / 2)),
        half: (size.x as f64 / 2.0, size.y as f64 / 2.0),
        r: radius as f64,
        angle: place.angle,
    };
    let paths = if radius == 0 {
        ring(&corners(&bounds).map(|p| place.apply(p)))
    } else {
        round_rect(&bounds, radius, place)
    };
    (paths, Some(area))
}

fn round_rect(Rect { min, max }: &Rect, radius: Nm, place: &Placement) -> Vec<Path> {
    let go = |p: Point| place.apply(p);
    let slant = (radius as f64 * (1.0 - 0.5f64.sqrt())).round() as Nm;
    let mut out = vec![];
    let mut last = go(Point::new(min.x, max.y - radius));
    // Each corner: where it is, and which way its two sides lead.
    for (corner, i, o) in [
        (*min, (0, 1), (1, 0)),
        (Point::new(max.x, min.y), (-1, 0), (0, 1)),
        (*max, (0, -1), (-1, 0)),
        (Point::new(min.x, max.y), (1, 0), (0, -1)),
    ] {
        let start = go(corner + Point::new(i.0 * radius, i.1 * radius));
        let end = go(corner + Point::new(o.0 * radius, o.1 * radius));
        out.push(Path::Line(last, start));
        out.push(Path::Arc(Arc3 {
            start,
            mid: go(corner + Point::new((i.0 + o.0) * slant, (i.1 + o.1) * slant)),
            end,
        }));
        last = end;
    }
    out
}
