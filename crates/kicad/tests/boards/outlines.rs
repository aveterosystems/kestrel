//! Shapes, pads and lines as they are compared: by the dots at their corners, and by their ends and middles.

use ecad_model::*;

/// A round dot, or with no radius a corner. Shapes are compared by the outline round their dots.
pub type Dot = (Point, f64);

/// How far dots reach in 16 directions.
pub fn reach(dots: &[Dot]) -> [f64; 16] {
    std::array::from_fn(|n| {
        let (s, c) = (n as f64 * std::f64::consts::TAU / 16.0).sin_cos();
        let far = dots.iter().map(|(p, r)| p.x as f64 * c + p.y as f64 * s + r);
        far.fold(f64::MIN, f64::max)
    })
}

/// The area of an outline in square millimetres.
pub fn area(p: &[Point]) -> f64 {
    let twice: i128 = (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.x as i128 * b.y as i128 - b.x as i128 * a.y as i128
        })
        .sum();
    twice.unsigned_abs() as f64 / 2e12
}

/// The outline of a drawn shape as dots.
pub fn shape_dots(s: &Shape) -> Vec<Dot> {
    let r = s.width as f64 / 2.0;
    let points = match &s.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(a) => a.flatten(1000),
        ShapeKind::Circle { centre, radius } => return vec![(*centre, *radius as f64 + r)],
        ShapeKind::Rect { a, b, .. } => vec![*a, *b, Point::new(a.x, b.y), Point::new(b.x, a.y)],
        ShapeKind::Polygon(p) => p[0].clone(),
        ShapeKind::Bezier(p) => p.to_vec(),
    };
    points.into_iter().map(|p| (p, r)).collect()
}

/// The copper of a pad as dots, relative to its hole and turned as on the board.
pub fn pad_dots(pad: &Pad) -> Vec<Dot> {
    let (w, h) = (pad.size.0 as f64 / 2.0, pad.size.1 as f64 / 2.0);
    let short = w.min(h) * 2.0;
    let corners = |x: f64, y: f64, r: f64| {
        [(-x, -y), (x, -y), (x, y), (-x, y)]
            .map(|(x, y)| (Point::new(x.round() as i64, y.round() as i64), r))
            .to_vec()
    };
    let dots = match &pad.shape {
        PadShape::Circle => vec![(Point::ZERO, w)],
        PadShape::Rect => corners(w, h, 0.0),
        PadShape::Oval => corners(w - short / 2.0, h - short / 2.0, short / 2.0),
        PadShape::RoundRect { ratio } => corners(w - short * ratio, h - short * ratio, short * ratio),
        PadShape::Trapezoid { delta } => {
            let (dx, dy) = (delta.x as f64 / 2.0, delta.y as f64 / 2.0);
            [
                (-w - dy, h + dx),
                (-w + dy, -h - dx),
                (w - dy, -h + dx),
                (w + dy, h - dx),
            ]
            .map(|(x, y)| (Point::new(x.round() as i64, y.round() as i64), 0.0))
            .to_vec()
        }
        PadShape::Chamfered {
            ratio,
            round,
            corners: cut,
        } => {
            let mut dots = Vec::new();
            for (n, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .enumerate()
            {
                let at = |dx: f64, dy: f64| Point::new((x * (w - dx)).round() as i64, (y * (h - dy)).round() as i64);
                if cut[n] {
                    dots.extend([(at(short * ratio, 0.0), 0.0), (at(0.0, short * ratio), 0.0)]);
                } else {
                    let r = short * round;
                    dots.push((at(r, r), r));
                }
            }
            dots
        }
        PadShape::Custom { rect, parts } => {
            let mut dots = if *rect {
                corners(w, h, 0.0)
            } else {
                vec![(Point::ZERO, w)]
            };
            dots.extend(parts.iter().flat_map(shape_dots));
            dots
        }
    };
    dots.into_iter()
        .map(|(p, r)| ((p + pad.offset).rotated(pad.angle), r))
        .collect()
}

/// Net, width, both ends and the middle. Sorted lists of these are searched by [`find`].
pub type Line = (String, i64, Point, Point, Point);

pub fn line(a: Point, b: Point, middle: Option<Point>, width: i64, net: String) -> Line {
    let straight = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    (net, width, a.min(b), a.max(b), middle.unwrap_or(straight))
}

pub fn half(a: &Arc3) -> Option<Point> {
    let s = a.sweep()?;
    let (y, x) = (s.from + s.by / 2.0).sin_cos();
    Some(Point::new((s.cx + s.radius * x) as i64, (s.cy + s.radius * y) as i64))
}

/// Whether a line is in a sorted list, whichever way round.
pub fn find(one: &Line, list: &[Line]) -> bool {
    // KiCad works the ends of an arc out again, which moves them a little.
    const NEAR: i64 = 200;
    let near = |a: Point, b: Point, by: i64| (a - b).x.abs() < by && (a - b).y.abs() < by;
    let before = |x: i64| list.partition_point(|o| (&o.0, o.1, o.2.x) < (&one.0, one.1, x));
    // The two ends of an upright arc may change places.
    let ends = |o: &Line| {
        (near(o.2, one.2, NEAR) && near(o.3, one.3, NEAR)) || (near(o.2, one.3, NEAR) && near(o.3, one.2, NEAR))
    };
    list[before(one.2.x - NEAR)..before(one.2.x + NEAR)]
        .iter()
        .any(|o| ends(o) && near(o.4, one.4, 2000))
}

/// The lines and arcs of an outline. Rounded corners and curves are left out.
pub fn shape_lines(kind: &ShapeKind) -> Vec<(Point, Point, Option<Point>)> {
    let round = |p: &[Point]| (0..p.len()).map(|n| (p[n], p[(n + 1) % p.len()], None)).collect();
    match kind {
        ShapeKind::Line { start, end } => vec![(*start, *end, None)],
        ShapeKind::Arc(a) => vec![(a.start, a.end, half(a))],
        ShapeKind::Rect { a, b, radius: 0 } => round(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)]),
        ShapeKind::Polygon(p) => round(&p[0]),
        ShapeKind::Circle { centre, radius } => {
            let at = |x, y| *centre + Point::new(x * radius, y * radius);
            vec![
                (at(-1, 0), at(1, 0), Some(at(0, 1))),
                (at(-1, 0), at(1, 0), Some(at(0, -1))),
            ]
        }
        ShapeKind::Rect { .. } | ShapeKind::Bezier(_) => Vec::new(),
    }
}
