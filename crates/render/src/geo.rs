//! Board items as plain solids. Drawing, picking and lighting all start from these.

use std::f64::consts::{PI, TAU};

use ecad_model::*;

/// How far a flattened curve may stray from the real one.
pub const TOLERANCE: Nm = 1000;

#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// A line with round ends. With both ends in one place it is a disc.
    Line { a: Point, b: Point, r: f64 },
    /// A round-ended arc, `half` radians either side of `mid`, with y pointing down.
    Arc {
        c: Point,
        radius: f64,
        mid: f64,
        half: f64,
        r: f64,
        /// The arc runs from `mid + half` to `mid - half`.
        back: bool,
    },
    /// A box with round corners, turned by `angle` degrees.
    Box {
        c: Point,
        half: (f64, f64),
        r: f64,
        angle: f64,
    },
    /// A filled outline with holes.
    Poly(Polygon),
}

fn at(c: Point, x: f64, y: f64) -> Point {
    Point::new(c.x + x.round() as Nm, c.y + y.round() as Nm)
}

pub fn line_distance(p: Point, a: Point, b: Point) -> f64 {
    let along = along(p, a, b);
    let d = b - a;
    let q = p - a;
    (q.x as f64 - along * d.x as f64).hypot(q.y as f64 - along * d.y as f64)
}

/// How far along a line the nearest place to `p` is, from 0 to 1.
pub fn along(p: Point, a: Point, b: Point) -> f64 {
    let (d, q) = (b - a, p - a);
    let (dx, dy) = (d.x as f64, d.y as f64);
    let len = dx * dx + dy * dy;
    if len == 0.0 {
        0.0
    } else {
        ((q.x as f64 * dx + q.y as f64 * dy) / len).clamp(0.0, 1.0)
    }
}

pub fn inside(p: Point, rings: &[Vec<Point>]) -> bool {
    let mut odd = false;
    for ring in rings {
        let Some(&last) = ring.last() else { continue };
        let mut b = last;
        for &a in ring {
            if (a.y > p.y) != (b.y > p.y) {
                let x = (b.x - a.x) as f64 * (p.y - a.y) as f64 / (b.y - a.y) as f64 + a.x as f64;
                odd ^= (p.x as f64) < x;
            }
            b = a;
        }
    }
    odd
}

/// Consecutive pairs of a ring, the closing one included.
pub fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

impl Solid {
    pub fn disc(c: Point, r: f64) -> Self {
        Self::Line { a: c, b: c, r }
    }

    pub fn arc(arc: &Arc3, r: f64) -> Vec<Self> {
        match arc.sweep() {
            // The graphics card works in 32 bits, and a circle this large has its middle out of reach.
            Some(s) if s.radius < 500.0 * MM as f64 => vec![Self::Arc {
                c: Point::new(s.cx.round() as Nm, s.cy.round() as Nm),
                radius: s.radius,
                mid: s.from + s.by / 2.0,
                half: s.by.abs() / 2.0,
                r,
                back: s.by < 0.0,
            }],
            _ => arc
                .flatten(TOLERANCE)
                .windows(2)
                .map(|w| Self::Line { a: w[0], b: w[1], r })
                .collect(),
        }
    }

    pub fn bounds(&self) -> Rect {
        match self {
            Self::Line { a, b, r } => Rect::around([*a, *b]).grown(r.ceil() as Nm),
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let mut out =
                    Rect::around([-half, *half].map(|h| at(*c, radius * (mid + h).cos(), radius * (mid + h).sin())));
                for quarter in 0..4 {
                    let a = quarter as f64 * PI / 2.0;
                    let off = (a - mid + PI).rem_euclid(TAU) - PI;
                    if off.abs() <= *half {
                        out.add(at(*c, radius * a.cos(), radius * a.sin()));
                    }
                }
                out.grown(r.ceil() as Nm)
            }
            Self::Box { .. } => Rect::around(self.outline(TOLERANCE).concat()).grown(1),
            Self::Poly(rings) => Rect::around(rings.iter().flatten().copied()),
        }
    }

    /// Below zero inside.
    pub fn distance(&self, p: Point) -> f64 {
        match self {
            Self::Line { a, b, r } => line_distance(p, *a, *b) - r,
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let q = p - *c;
                let (x, y) = (q.x as f64, q.y as f64);
                let off = (y.atan2(x) - mid + PI).rem_euclid(TAU) - PI;
                if off.abs() <= *half {
                    (x.hypot(y) - radius).abs() - r
                } else {
                    let end = mid + half.copysign(off);
                    (x - radius * end.cos()).hypot(y - radius * end.sin()) - r
                }
            }
            Self::Box { c, half, r, angle } => {
                let q = (p - *c).rotated(-angle);
                let (x, y) = ((q.x as f64).abs() - half.0 + r, (q.y as f64).abs() - half.1 + r);
                x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - r
            }
            Self::Poly(rings) => {
                let d = rings
                    .iter()
                    .flat_map(|r| edges(r))
                    .map(|(a, b)| line_distance(p, a, b))
                    .fold(f64::MAX, f64::min);
                if inside(p, rings) { -d } else { d }
            }
        }
    }

    /// The edge of the solid as closed rings, never further than `tolerance` from the real one.
    pub fn outline(&self, tolerance: Nm) -> Polygon {
        let fan = |out: &mut Vec<Point>, c: Point, r: f64, from: f64, by: f64| {
            if r < 1.0 {
                return out.push(c);
            }
            let step = 2.0 * (1.0 - (tolerance as f64 / r).min(1.0)).acos();
            let n = (by.abs() / step).ceil().max(1.0) as usize;
            out.extend((0..=n).map(|i| {
                let a = from + by * i as f64 / n as f64;
                at(c, r * a.cos(), r * a.sin())
            }));
        };
        let mut ring = vec![];
        match self {
            Self::Line { a, b, r } => {
                let d = *b - *a;
                let dir = (d.y as f64).atan2(d.x as f64);
                fan(&mut ring, *a, *r, dir + PI / 2.0, PI);
                fan(&mut ring, *b, *r, dir - PI / 2.0, PI);
            }
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                if *half >= PI - 1e-9 {
                    let mut inner = vec![];
                    fan(&mut ring, *c, radius + r, 0.0, TAU);
                    fan(&mut inner, *c, radius - r, 0.0, TAU);
                    return if radius > r { vec![ring, inner] } else { vec![ring] };
                }
                let end = |s: f64| at(*c, radius * (mid + s * half).cos(), radius * (mid + s * half).sin());
                fan(&mut ring, *c, radius + r, mid - half, half * 2.0);
                fan(&mut ring, end(1.0), *r, mid + half, PI);
                fan(&mut ring, *c, (radius - r).max(0.0), mid + half, -half * 2.0);
                fan(&mut ring, end(-1.0), *r, mid - half + PI, PI);
            }
            Self::Box { c, half, r, angle } => {
                let r = r.min(half.0).min(half.1);
                for (i, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                    .into_iter()
                    .enumerate()
                {
                    let corner = at(Point::ZERO, x * (half.0 - r), y * (half.1 - r));
                    fan(&mut ring, corner, r, i as f64 * PI / 2.0, PI / 2.0);
                }
                ring.iter_mut().for_each(|p| *p = p.rotated(*angle) + *c);
            }
            Self::Poly(rings) => return rings.clone(),
        }
        vec![ring]
    }

    pub fn touches(&self, area: &Rect) -> bool {
        if !self.bounds().intersects(area) {
            return false;
        }
        let corners = corners(area);
        let outline = self.outline(10 * TOLERANCE);
        outline.iter().flatten().any(|&p| area.contains(p))
            || self.distance(corners[0]) <= 0.0
            || outline
                .iter()
                .flat_map(|r| edges(r))
                .any(|(a, b)| edges(&corners).any(|(c, d)| cross(a, b, c, d)))
    }
}

pub fn corners(r: &Rect) -> [Point; 4] {
    [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)]
}

fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| {
        let (u, v) = (p - o, q - o);
        (u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64).signum()
    };
    side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
}

pub fn track(t: &Track) -> Vec<Solid> {
    let r = t.width as f64 / 2.0;
    match t.shape {
        TrackShape::Line { start, end } => vec![Solid::Line { a: start, b: end, r }],
        TrackShape::Arc(arc) => Solid::arc(&arc, r),
    }
}

/// The copper, mask opening or paste of a pad, `grow` larger on each side.
pub fn pad(pad: &Pad, place: &Placement, grow: (Nm, Nm)) -> Vec<Solid> {
    let c = pad_centre(pad, place);
    let (w, h) = (pad.size.0 as f64 / 2.0, pad.size.1 as f64 / 2.0);
    let (gx, gy) = (grow.0 as f64, grow.1 as f64);
    let half = ((w + gx).max(0.0), (h + gy).max(0.0));
    if half.0 == 0.0 || half.1 == 0.0 {
        return vec![];
    }
    let short = half.0.min(half.1);
    let rounded = |r: f64| {
        vec![Solid::Box {
            c,
            half,
            r: r.clamp(0.0, short),
            angle: pad.angle,
        }]
    };
    let turned = |points: Vec<Point>| points.into_iter().map(|p| p.rotated(pad.angle) + c).collect::<Vec<_>>();
    // A polygon grows by drawing a round line along its edge.
    // shortcut: these shapes do not shrink, so a paste margin below zero is ignored; offset them with i_overlay if it matters
    let grown = |ring: Vec<Point>| {
        let mut out: Vec<_> = if gx > 0.0 {
            edges(&ring).map(|(a, b)| Solid::Line { a, b, r: gx }).collect()
        } else {
            vec![]
        };
        out.push(Solid::Poly(vec![ring]));
        out
    };
    match &pad.shape {
        PadShape::Circle => vec![Solid::disc(c, half.0)],
        PadShape::Rect => rounded(0.0),
        PadShape::Oval => rounded(short),
        PadShape::RoundRect { ratio } => rounded(ratio * w.min(h) * 2.0 + gx),
        PadShape::Trapezoid { delta } => {
            let (dx, dy) = (delta.x as f64 / 2.0, delta.y as f64 / 2.0);
            let ring = [
                (-w - dy, h + dx),
                (w + dy, h - dx),
                (w - dy, -h + dx),
                (-w + dy, -h - dx),
            ];
            grown(turned(ring.map(|(x, y)| at(Point::ZERO, x, y)).to_vec()))
        }
        PadShape::Chamfered { ratio, round, corners } => {
            let side = w.min(h) * 2.0;
            let (cut, r) = (ratio * side, round * side);
            let mut ring = vec![];
            for (i, &chamfer) in corners.iter().enumerate() {
                let (x, y) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][i];
                if chamfer {
                    let two = [
                        at(Point::ZERO, x * w, y * (h - cut)),
                        at(Point::ZERO, x * (w - cut), y * h),
                    ];
                    ring.extend(if i % 2 == 0 { two } else { [two[1], two[0]] });
                } else {
                    let from = PI + i as f64 * PI / 2.0;
                    let n = if r > 0.0 { 16 } else { 0 };
                    ring.extend((0..=n).map(|k| {
                        let a = from + PI / 2.0 * k as f64 / 16.0;
                        at(Point::ZERO, x * (w - r) + r * a.cos(), y * (h - r) + r * a.sin())
                    }));
                }
            }
            grown(turned(ring))
        }
        PadShape::Custom { rect, parts } => {
            let mut out = if *rect {
                rounded(0.0)
            } else {
                vec![Solid::disc(c, short)]
            };
            let here = Placement {
                at: c,
                angle: pad.angle,
            };
            for part in parts {
                let mut wider = part.clone();
                wider.width += 2 * grow.0.max(0);
                shape(&wider, &here, &mut out);
            }
            out
        }
    }
}

pub fn pad_centre(pad: &Pad, place: &Placement) -> Point {
    place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

pub fn pad_hole(pad: &Pad, place: &Placement) -> Option<Solid> {
    let (w, h) = pad.drill?;
    let half = (w as f64 / 2.0, h as f64 / 2.0);
    Some(Solid::Box {
        c: place.apply(pad.at),
        half,
        r: half.0.min(half.1),
        angle: pad.angle,
    })
}

enum Path {
    Line(Point, Point),
    Arc(Arc3),
}

impl Path {
    fn length(&self) -> f64 {
        match self {
            Path::Line(a, b) => a.distance(*b),
            Path::Arc(a) => a.length(),
        }
    }

    /// The part between two distances from the start.
    fn part(&self, from: f64, to: f64) -> Path {
        let len = self.length().max(1.0);
        match self {
            Path::Line(a, b) => {
                let d = *b - *a;
                let p = |s: f64| at(*a, d.x as f64 * s / len, d.y as f64 * s / len);
                Path::Line(p(from), p(to))
            }
            Path::Arc(arc) => match arc.sweep() {
                Some(s) => {
                    let p = |d: f64| {
                        let a = s.from + s.by * d / len;
                        Point::new(
                            (s.cx + s.radius * a.cos()).round() as Nm,
                            (s.cy + s.radius * a.sin()).round() as Nm,
                        )
                    };
                    Path::Arc(Arc3 {
                        start: p(from),
                        mid: p((from + to) / 2.0),
                        end: p(to),
                    })
                }
                None => Path::Line(arc.start, arc.end),
            },
        }
    }

    fn solids(&self, r: f64, out: &mut Vec<Solid>) {
        match self {
            Path::Line(a, b) => out.push(Solid::Line { a: *a, b: *b, r }),
            Path::Arc(arc) => out.extend(Solid::arc(arc, r)),
        }
    }
}

/// Dash and gap lengths in line widths, from STROKE_PARAMS::Stroke in KiCad's
/// common/stroke_params.cpp and the ratios in common/render_settings.cpp.
/// Copyright The KiCad Developers.
fn dashes(style: LineStyle) -> &'static [f64] {
    match style {
        LineStyle::Solid => &[],
        LineStyle::Dash => &[11.0, 4.0],
        LineStyle::Dot => &[0.2, 4.0],
        LineStyle::DashDot => &[11.0, 4.0, 0.2, 4.0],
        LineStyle::DashDotDot => &[11.0, 4.0, 0.2, 4.0, 0.2, 4.0],
    }
}

/// Points on a cubic curve, close enough to pass for the real thing.
fn bezier([a, b, c, d]: &[Point; 4]) -> Vec<Point> {
    let reach = a.distance(*b) + b.distance(*c) + c.distance(*d);
    let n = ((reach / TOLERANCE as f64).sqrt().ceil() as usize).clamp(4, 200);
    let f = |t: f64, a: Nm, b: Nm, c: Nm, d: Nm| {
        let u = 1.0 - t;
        (u * u * u * a as f64 + 3.0 * u * u * t * b as f64 + 3.0 * u * t * t * c as f64 + t * t * t * d as f64).round()
            as Nm
    };
    (0..=n)
        .map(|i| i as f64 / n as f64)
        .map(|t| Point::new(f(t, a.x, b.x, c.x, d.x), f(t, a.y, b.y, c.y, d.y)))
        .collect()
}

pub fn shape(s: &Shape, place: &Placement, out: &mut Vec<Solid>) {
    let r = s.width as f64 / 2.0;
    let go = |p: Point| place.apply(p);
    let turn = |a: &Arc3| Arc3 {
        start: go(a.start),
        mid: go(a.mid),
        end: go(a.end),
    };
    let ring = |points: &[Point]| edges(points).map(|(a, b)| Path::Line(a, b)).collect::<Vec<_>>();
    let mut area = None;
    let paths = match &s.kind {
        ShapeKind::Line { start, end } => vec![Path::Line(go(*start), go(*end))],
        ShapeKind::Arc(a) => vec![Path::Arc(turn(a))],
        ShapeKind::Circle { centre, radius } => {
            let (c, off) = (go(*centre), Point::new(*radius, 0));
            area = Some(Solid::disc(c, *radius as f64));
            vec![Path::Arc(Arc3 {
                start: c + off,
                mid: c - off,
                end: c + off,
            })]
        }
        ShapeKind::Rect { a, b, radius } => {
            let bounds = Rect::around([*a, *b]);
            let (min, max) = (bounds.min, bounds.max);
            let size = max - min;
            let rr = (*radius).clamp(0, size.x.min(size.y) / 2);
            area = Some(Solid::Box {
                c: go(Point::new(min.x + size.x / 2, min.y + size.y / 2)),
                half: (size.x as f64 / 2.0, size.y as f64 / 2.0),
                r: rr as f64,
                angle: place.angle,
            });
            if rr == 0 {
                ring(&corners(&bounds).map(go))
            } else {
                let mut out = vec![];
                let mut last = go(Point::new(min.x, max.y - rr));
                let slant = (rr as f64 * (1.0 - 0.5f64.sqrt())).round() as Nm;
                // Each corner: where it is, and which way its two sides lead.
                for (c, i, o) in [
                    (min, (0, 1), (1, 0)),
                    (Point::new(max.x, min.y), (-1, 0), (0, 1)),
                    (max, (0, -1), (-1, 0)),
                    (Point::new(min.x, max.y), (1, 0), (0, -1)),
                ] {
                    let start = go(c + Point::new(i.0 * rr, i.1 * rr));
                    let end = go(c + Point::new(o.0 * rr, o.1 * rr));
                    out.push(Path::Line(last, start));
                    out.push(Path::Arc(Arc3 {
                        start,
                        mid: go(c + Point::new((i.0 + o.0) * slant, (i.1 + o.1) * slant)),
                        end,
                    }));
                    last = end;
                }
                out
            }
        }
        ShapeKind::Polygon(rings) => {
            let rings: Polygon = rings.iter().map(|r| r.iter().map(|&p| go(p)).collect()).collect();
            let paths = rings.iter().flat_map(|r| ring(r)).collect();
            area = Some(Solid::Poly(rings));
            paths
        }
        ShapeKind::Bezier(points) => bezier(&points.map(go))
            .windows(2)
            .map(|w| Path::Line(w[0], w[1]))
            .collect(),
    };
    let filled = matches!(s.fill, Fill::Solid) && area.is_some();
    // With neither a stroke nor a fill there would be nothing to see, so it gets a hairline.
    if s.width > 0 || !filled {
        let pattern: Vec<f64> = dashes(s.style).iter().map(|d| d * s.width as f64).collect();
        for path in &paths {
            let len = path.length();
            if pattern.is_empty() || s.width == 0 || len / s.width as f64 > 1e6 {
                path.solids(r, out);
                continue;
            }
            let mut from = 0.0;
            for (i, step) in pattern.iter().cycle().enumerate() {
                if from >= len {
                    break;
                }
                if i % 2 == 0 {
                    path.part(from, (from + step).min(len)).solids(r, out);
                }
                from += step;
            }
        }
    }
    let Some(area) = area else { return };
    match s.fill {
        Fill::None => {}
        Fill::Solid => out.push(area),
        hatch => {
            // Line width and spacing as in KiCad: EDA_SHAPE::GetHatchLineWidth and GetHatchLineSpacing.
            let slopes: &[i64] = match hatch {
                Fill::Hatch => &[-1],
                Fill::ReverseHatch => &[1],
                _ => &[1, -1],
            };
            let rings = area.outline(TOLERANCE);
            let pitch = s.width.max(1) * 10;
            out.extend(
                hatch_lines(&rings, slopes, pitch)
                    .into_iter()
                    .map(|(a, b)| Solid::Line { a, b, r }),
            );
        }
    }
}

/// Diagonal lines cut to an outline. Ported from SHAPE_POLY_SET::GenerateHatchLines in KiCad's
/// libs/kimath/src/geometry/shape_poly_set.cpp and EDA_SHAPE::UpdateHatching in common/eda_shape.cpp.
/// Copyright The KiCad Developers.
pub fn hatch_lines(rings: &[Vec<Point>], slopes: &[i64], pitch: Nm) -> Vec<(Point, Point)> {
    let bounds = Rect::around(rings.iter().flatten().copied());
    if bounds.is_empty() {
        return vec![];
    }
    let size = bounds.max - bounds.min;
    let pitch = pitch.max(size.x.max(size.y) / 100).max(1);
    let mut out = vec![];
    for &slope in slopes {
        // Every line has the same y - slope * x, so measure each corner by that.
        let level = |p: Point| p.y - slope * p.x;
        let mut hits: Vec<(i64, f64)> = vec![];
        for (a, b) in rings.iter().flat_map(|r| edges(r)) {
            let (la, lb) = (level(a), level(b));
            let (low, high) = (la.min(lb), la.max(lb));
            let mut k = low.div_euclid(pitch) + i64::from(low.rem_euclid(pitch) != 0);
            // The upper end belongs to the next edge, so a line through a corner counts once.
            while k * pitch < high {
                let t = (k * pitch - la) as f64 / (lb - la) as f64;
                hits.push((k, a.x as f64 + t * (b.x - a.x) as f64));
                k += 1;
            }
        }
        hits.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
        for line in hits.chunk_by(|p, q| p.0 == q.0) {
            // A line that only touches a corner has no length.
            for pair in line.as_chunks::<2>().0.iter().filter(|p| p[0].1 != p[1].1) {
                let p = |x: f64| Point::new(x.round() as Nm, (x * slope as f64).round() as Nm + line[0].0 * pitch);
                out.push((p(pair[0].1), p(pair[1].1)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 2.0
    }

    #[test]
    fn distances_are_right_for_each_solid() {
        let line = Solid::Line {
            a: Point::ZERO,
            b: Point::new(1000, 0),
            r: 100.0,
        };
        assert!(close(line.distance(Point::new(500, 300)), 200.0));
        assert!(close(line.distance(Point::new(1300, 400)), 400.0));
        let boxed = Solid::Box {
            c: Point::new(5000, 5000),
            half: (1000.0, 500.0),
            r: 200.0,
            angle: 90.0,
        };
        assert!(close(boxed.distance(Point::new(5000, 6200)), 200.0));
        assert!(close(boxed.distance(Point::new(5600, 5000)), 100.0));
        assert!(close(boxed.distance(Point::new(5000, 5000)), -500.0));
        let ring = Solid::Poly(vec![
            corners(&Rect::around([Point::ZERO, Point::new(1000, 1000)])).to_vec(),
        ]);
        assert!(close(ring.distance(Point::new(500, 900)), -100.0));
        assert!(close(ring.distance(Point::new(1300, 500)), 300.0));
    }

    #[test]
    fn an_arc_is_measured_from_its_ends_past_its_sweep() {
        let r = MM as f64;
        for (mid, inside) in [
            (Point::mm(0.5f64.sqrt(), 0.5f64.sqrt()), true),
            (Point::mm(-(0.5f64.sqrt()), -(0.5f64.sqrt())), false),
        ] {
            let arc = Arc3 {
                start: Point::new(MM, 0),
                mid,
                end: Point::new(0, MM),
            };
            let [s] = Solid::arc(&arc, 1000.0).try_into().unwrap();
            let on = s.distance(Point::mm(0.5f64.sqrt(), 0.5f64.sqrt()));
            assert_eq!(on < 0.0, inside, "{on}");
            assert!(close(s.distance(Point::new(MM, 0)), -1000.0));
            let b = s.bounds();
            assert_eq!(b.min.x < -MM / 2, !inside);
            assert!(b.max.x as f64 >= r);
        }
    }

    #[test]
    fn outlines_follow_the_solid() {
        let arc = Arc3 {
            start: Point::mm(1.0, 0.0),
            mid: Point::mm(0.0, -1.0),
            end: Point::mm(-1.0, 0.0),
        };
        let mut all = Solid::arc(&arc, 1e5);
        all.push(Solid::Line {
            a: Point::ZERO,
            b: Point::mm(3.0, 1.0),
            r: 2e5,
        });
        all.push(Solid::Box {
            c: Point::mm(1.0, 2.0),
            half: (5e5, 3e5),
            r: 1e5,
            angle: 30.0,
        });
        for s in all {
            for p in s.outline(1000).concat() {
                assert!(s.distance(p).abs() < 3.0, "{s:?} {p:?} {}", s.distance(p));
            }
        }
    }

    #[test]
    fn hatching_stays_inside_and_skips_holes() {
        let square = |r: f64| corners(&Rect::around([Point::mm(-r, -r), Point::mm(r, r)])).to_vec();
        let rings = vec![square(5.0), square(2.0)];
        let lines = hatch_lines(&rings, &[1, -1], MM);
        assert!(lines.len() > 30);
        for (a, b) in lines {
            let mid = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
            assert!(inside(mid, &rings));
            assert_eq!((b.y - a.y).abs(), (b.x - a.x).abs());
        }
    }

    #[test]
    fn dashes_leave_gaps() {
        let mut s = Shape {
            kind: ShapeKind::Line {
                start: Point::ZERO,
                end: Point::mm(15.0, 0.0),
            },
            width: MM / 10,
            style: LineStyle::Dash,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let mut out = vec![];
        shape(&s, &Placement::default(), &mut out);
        assert_eq!(out.len(), 10);
        let on = |out: &[Solid], x: f64| out.iter().any(|s| s.distance(Point::mm(x, 0.0)) <= 0.0);
        assert!(on(&out, 0.5) && !on(&out, 1.3) && on(&out, 1.6));
        s.style = LineStyle::Solid;
        out.clear();
        shape(&s, &Placement::default(), &mut out);
        assert_eq!(out.len(), 1);
    }
}
