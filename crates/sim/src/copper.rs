//! Turning the board's items into plain copper outlines, one joined set per net and layer.

use std::f64::consts::{PI, TAU};

use ecad_model::{
    Arc3, Board, Fill, Footprint, LayerId, NetId, Nm, Pad, PadKind, PadShape, Point, Shape, ShapeKind, Track,
    TrackShape, Via,
};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;

/// How far a drawn curve may stray from the true one. Circles keep their exact area.
const CURVE: f64 = 2000.0;

/// Closed outlines, outside anticlockwise and holes clockwise (or both the other way round).
pub(crate) type Outlines = Vec<Vec<Point>>;

fn at(x: f64, y: f64) -> Point {
    Point::new(x.round() as Nm, y.round() as Nm)
}

fn steps(radius: f64, sweep: f64) -> usize {
    let step = 2.0 * (1.0 - (CURVE / radius).min(1.0)).acos();
    ((sweep.abs() / step).ceil() as usize)
        .max((sweep.abs() / (PI / 4.0)).ceil() as usize)
        .max(1)
}

pub(crate) fn circle(c: Point, radius: f64) -> Vec<Point> {
    let n = steps(radius, TAU);
    let turn = TAU / n as f64;
    // The polygon with the same area as the circle, so sheet and contact areas are not biased.
    let r = radius * (turn / turn.sin()).sqrt();
    (0..n)
        .map(|i| {
            let (s, k) = (turn * i as f64).sin_cos();
            at(c.x as f64 + r * k, c.y as f64 + r * s)
        })
        .collect()
}

fn half_turn(out: &mut Vec<Point>, c: (f64, f64), r: f64, from: f64) {
    let n = steps(r, PI);
    let turn = PI / n as f64;
    for i in 0..=n {
        let (s, k) = (from + turn * i as f64).sin_cos();
        // The ends stay true so that the sides are exact, and the rest bulges to keep the area.
        let r = if i == 0 || i == n {
            r
        } else {
            r * (turn / turn.sin()).sqrt()
        };
        out.push(at(c.0 + r * k, c.1 + r * s));
    }
}

/// A straight stroke with round ends.
pub(crate) fn capsule(a: Point, b: Point, width: f64) -> Vec<Point> {
    let r = width / 2.0;
    if a == b {
        return circle(a, r);
    }
    let dir = ((b.y - a.y) as f64).atan2((b.x - a.x) as f64);
    let mut out = Vec::new();
    half_turn(&mut out, (b.x as f64, b.y as f64), r, dir - PI / 2.0);
    half_turn(&mut out, (a.x as f64, a.y as f64), r, dir + PI / 2.0);
    out
}

fn arc_stroke(arc: &Arc3, width: f64, out: &mut Outlines) {
    let r = width / 2.0;
    let sweep = arc.sweep().filter(|s| s.radius > r * 1.01);
    let Some(s) = sweep else {
        let pts = arc.flatten(CURVE as Nm);
        out.extend(pts.windows(2).map(|w| capsule(w[0], w[1], width)));
        return;
    };
    // Arcs over half a turn are cut in two so that no outline can overlap itself.
    let parts = if s.by.abs() > PI { 2 } else { 1 };
    for part in 0..parts {
        let by = s.by / parts as f64;
        let from = s.from + by * part as f64;
        let n = steps(s.radius + r, by);
        let turn = by / n as f64;
        let fix = (turn / turn.sin()).sqrt();
        let along = |i: usize, radius: f64| {
            // The ends stay true so that the caps meet the sides.
            let radius = if i == 0 || i == n { radius } else { radius * fix };
            let (sin, cos) = (from + turn * i as f64).sin_cos();
            at(s.cx + radius * cos, s.cy + radius * sin)
        };
        let mut ring: Vec<Point> = (0..=n).map(|i| along(i, s.radius + r)).collect();
        ring.extend((0..=n).rev().map(|i| along(i, s.radius - r)));
        out.push(ring);
        for a in [from, from + by] {
            out.push(circle(at(s.cx + s.radius * a.cos(), s.cy + s.radius * a.sin()), r));
        }
    }
}

pub(crate) fn track(t: &Track, out: &mut Outlines) {
    match &t.shape {
        TrackShape::Line { start, end } => out.push(capsule(*start, *end, t.width as f64)),
        TrackShape::Arc(a) => arc_stroke(a, t.width as f64, out),
    }
}

fn stroke(points: &[Point], closed: bool, width: f64, out: &mut Outlines) {
    if width <= 0.0 {
        return;
    }
    out.extend(points.windows(2).map(|w| capsule(w[0], w[1], width)));
    if let (true, [first, .., last]) = (closed, points) {
        out.push(capsule(*last, *first, width));
    }
}

/// The copper of a drawn shape. Hatched fills count as their outline only.
pub(crate) fn shape(s: &Shape, out: &mut Outlines) {
    let w = s.width as f64;
    let solid = s.fill == Fill::Solid;
    match &s.kind {
        ShapeKind::Line { start, end } if w > 0.0 => out.push(capsule(*start, *end, w)),
        ShapeKind::Line { .. } => {}
        ShapeKind::Arc(a) if w > 0.0 => arc_stroke(a, w, out),
        ShapeKind::Arc(_) => {}
        ShapeKind::Circle { centre, radius } => {
            if solid {
                out.push(circle(*centre, *radius as f64 + w / 2.0));
            } else {
                stroke(&circle(*centre, *radius as f64), true, w, out);
            }
        }
        ShapeKind::Rect { a, b, radius } => {
            let ring = rounded_box(*a, *b, *radius);
            stroke(&ring, true, w, out);
            if solid {
                out.push(ring);
            }
        }
        ShapeKind::Polygon(rings) => {
            rings.iter().for_each(|r| stroke(r, true, w, out));
            if solid {
                // Holes need the even-odd rule, so they are cut out here, before pieces are joined.
                out.extend(pieces(rings, FillRule::EvenOdd).into_iter().map(cut));
            }
        }
        ShapeKind::Bezier(p) => stroke(&bezier(p), false, w, out),
    }
}

pub(crate) fn bezier(p: &[Point; 4]) -> Vec<Point> {
    let one = |i: i32| {
        let t = i as f64 / 32.0;
        let u = 1.0 - t;
        let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let sum = |f: fn(&Point) -> Nm| (0..4).map(|j| k[j] * f(&p[j]) as f64).sum::<f64>();
        at(sum(|p| p.x), sum(|p| p.y))
    };
    (0..=32).map(one).collect()
}

pub(crate) fn rounded_box(a: Point, b: Point, radius: Nm) -> Vec<Point> {
    let c = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    let size = ((b.x - a.x).abs() as f64, (b.y - a.y).abs() as f64);
    rounded(size, [radius as f64; 4], [false; 4])
        .into_iter()
        .map(|p| p + c)
        .collect()
}

/// A box about the origin whose corners are rounded by `r`, or cut straight where `cut` says so.
/// Corners run clockwise from the top left.
fn rounded(size: (f64, f64), r: [f64; 4], cut: [bool; 4]) -> Vec<Point> {
    let (hx, hy) = (size.0 / 2.0, size.1 / 2.0);
    let mut out = Vec::new();
    for (i, (sx, sy)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let r = r[i].min(hx).min(hy);
        let c = (sx * (hx - r), sy * (hy - r));
        let from = PI + i as f64 * PI / 2.0;
        let n = if cut[i] { 1 } else { steps(r.max(1.0), PI / 2.0) };
        if r <= 0.0 {
            out.push(at(sx * hx, sy * hy));
            continue;
        }
        for k in 0..=n {
            let (s, co) = (from + PI / 2.0 * k as f64 / n as f64).sin_cos();
            out.push(at(c.0 + r * co, c.1 + r * s));
        }
    }
    out.dedup();
    out
}

/// Where a pad's hole is on the board.
pub(crate) fn pad_centre(fp: &Footprint, pad: &Pad) -> Point {
    fp.place.apply(pad.at)
}

pub(crate) fn pad(fp: &Footprint, pad: &Pad, out: &mut Outlines) {
    let (w, h) = (pad.size.0 as f64, pad.size.1 as f64);
    let short = w.min(h);
    let mut local = Outlines::new();
    match &pad.shape {
        PadShape::Circle => local.push(circle(Point::ZERO, w / 2.0)),
        PadShape::Rect => local.push(rounded((w, h), [0.0; 4], [false; 4])),
        PadShape::Oval => {
            let d = at((w - short) / 2.0, (h - short) / 2.0);
            local.push(capsule(-d, d, short));
        }
        PadShape::RoundRect { ratio } => local.push(rounded((w, h), [ratio * short; 4], [false; 4])),
        PadShape::Trapezoid { delta } => {
            let (hx, hy, dx, dy) = (w / 2.0, h / 2.0, delta.x as f64 / 2.0, delta.y as f64 / 2.0);
            local.push(vec![
                at(-hx - dy, hy + dx),
                at(hx + dy, hy - dx),
                at(hx - dy, -hy + dx),
                at(-hx + dy, -hy - dx),
            ]);
        }
        PadShape::Chamfered { ratio, round, corners } => {
            let r = corners.map(|cut| if cut { ratio } else { round } * short);
            local.push(rounded((w, h), r, *corners));
        }
        PadShape::Custom { rect, parts } => {
            local.push(if *rect {
                rounded((w, h), [0.0; 4], [false; 4])
            } else {
                circle(Point::ZERO, w / 2.0)
            });
            parts.iter().for_each(|s| shape(s, &mut local));
        }
    }
    let centre = pad_centre(fp, pad);
    let place = |p: Point| (p + pad.offset).rotated(pad.angle) + centre;
    out.extend(
        local
            .into_iter()
            .map(|ring| ring.into_iter().map(place).collect::<Vec<_>>()),
    );
}

pub(crate) fn via_pad(v: &Via) -> Vec<Point> {
    circle(v.at, v.size as f64 / 2.0)
}

/// Twice the area, positive one way round and negative the other.
fn doubled_area(ring: &[Point]) -> f64 {
    let Some(&o) = ring.first() else { return 0.0 };
    let cross = |a: Point, b: Point| (a.x - o.x) as f64 * (b.y - o.y) as f64 - (b.x - o.x) as f64 * (a.y - o.y) as f64;
    ring.windows(2).map(|w| cross(w[0], w[1])).sum()
}

/// Runs an outline and its holes together, there and back along cuts that hold no area. Holes then
/// survive being joined with other pieces.
fn cut(piece: Outlines) -> Vec<Point> {
    let start = piece.iter().flatten().next().copied();
    let mut out = Vec::new();
    for ring in piece {
        let first = ring.first().copied();
        out.extend(ring);
        out.extend(first);
        out.extend(start);
    }
    out
}

/// One set of outlines that never overlap, whatever overlapped before.
pub(crate) fn join(rings: &[Vec<Point>], rule: FillRule) -> Outlines {
    pieces(rings, rule).into_iter().flatten().collect()
}

/// The same, as one set of outlines for each piece of copper: the outside first, then its holes.
pub(crate) fn pieces(rings: &[Vec<Point>], rule: FillRule) -> Vec<Outlines> {
    let Some(&origin) = rings.iter().flatten().next() else {
        return vec![];
    };
    let mut overlay = Overlay::<i64>::new(rings.iter().map(Vec::len).sum());
    for ring in rings.iter().filter(|r| r.len() > 2) {
        let to = |p: &Point| IntPoint::new(p.x - origin.x, p.y - origin.y);
        // Every piece has to turn the same way, or two that overlap would cancel out.
        if rule == FillRule::NonZero && doubled_area(ring) < 0.0 {
            overlay.add_path_iter(ring.iter().rev().map(to), ShapeType::Subject);
        } else {
            overlay.add_path_iter(ring.iter().map(to), ShapeType::Subject);
        }
    }
    let back = |p: IntPoint<i64>| Point::new(p.x + origin.x, p.y + origin.y);
    let joined = overlay.overlay(OverlayRule::Subject, rule);
    joined
        .into_iter()
        .map(|p| p.into_iter().map(|ring| ring.into_iter().map(back).collect()).collect())
        .collect()
}

/// All copper on a layer, joined. `net` limits it to one net; without it every net counts.
pub(crate) fn on_layer(board: &Board, layer: LayerId, net: Option<NetId>) -> Outlines {
    let ours = |n: NetId| net.is_none_or(|want| want == n);
    let mut rings = Outlines::new();
    for t in board.tracks.iter().filter(|t| t.layer == layer && ours(t.net)) {
        track(t, &mut rings);
    }
    for v in board.vias.iter().filter(|v| v.pads.contains(layer) && ours(v.net)) {
        rings.push(via_pad(v));
    }
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    for z in zones.filter(|z| z.keepout.is_none() && ours(z.net)) {
        rings.extend(z.fills.iter().filter(|f| f.layer == layer).map(|f| f.outline.clone()));
    }
    for s in board.shapes.iter().filter(|s| s.layer == layer && ours(s.net)) {
        shape(s, &mut rings);
    }
    for fp in board.footprints.iter() {
        for s in fp.shapes.iter().filter(|s| s.layer == layer && ours(s.net)) {
            let start = rings.len();
            shape(s, &mut rings);
            rings[start..]
                .iter_mut()
                .flatten()
                .for_each(|p| *p = fp.place.apply(*p));
        }
        for p in &fp.pads {
            if p.layers.contains(layer) && p.kind != PadKind::Unplated && ours(p.net) {
                pad(fp, p, &mut rings);
            }
        }
    }
    join(&rings, FillRule::NonZero)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{MM, mm};

    pub(crate) fn area_mm2(rings: &[Vec<Point>]) -> f64 {
        let closed = |r: &Vec<Point>| doubled_area(r) / 2.0;
        rings.iter().map(closed).sum::<f64>().abs() / (MM * MM) as f64
    }

    #[test]
    fn curves_keep_their_area() {
        for r in [0.05, 0.225, 1.0, 20.0] {
            let got = area_mm2(&[circle(Point::mm(100.0, 80.0), mm(r) as f64)]);
            assert!((got / (PI * r * r) - 1.0).abs() < 1e-4, "{r}: {got}");
        }
        let mut ring = vec![];
        let c = Point::mm(3.0, 4.0);
        let arc = Arc3 {
            start: c + Point::mm(2.0, 0.0),
            mid: c + Point::mm(-2.0, 0.0),
            end: c + Point::mm(0.0, -2.0),
        };
        arc_stroke(&arc, mm(0.5) as f64, &mut ring);
        let exact = arc.length() / MM as f64 * 0.5 + PI * 0.25 * 0.25;
        let got = area_mm2(&join(&ring, FillRule::NonZero));
        assert!((got / exact - 1.0).abs() < 2e-3, "{got} {exact}");
    }

    #[test]
    fn overlaps_count_once_and_holes_stay_open() {
        let square = |x: f64, s: f64| {
            vec![
                Point::mm(x, 0.0),
                Point::mm(x + s, 0.0),
                Point::mm(x + s, s),
                Point::mm(x, s),
            ]
        };
        let mut reversed = square(1.0, 2.0);
        reversed.reverse();
        assert_eq!(area_mm2(&join(&[square(0.0, 2.0), reversed], FillRule::NonZero)), 6.0);
        // A hole joined to the outside by a cut, as zone fills are stored.
        let slit = [
            (0., 0.),
            (4., 0.),
            (4., 4.),
            (0., 4.),
            (0., 1.),
            (1., 1.),
            (1., 3.),
            (3., 3.),
            (3., 1.),
            (0., 1.),
        ];
        let ring = slit.map(|(x, y)| Point::mm(x, y)).to_vec();
        assert_eq!(area_mm2(&join(&[ring], FillRule::NonZero)), 12.0);
        let holed = cut(vec![square(0.0, 4.0), square(1.0, 1.0).into_iter().rev().collect()]);
        assert_eq!(area_mm2(&join(&[holed, square(10.0, 1.0)], FillRule::NonZero)), 16.0);
    }

    #[test]
    fn pads_have_the_area_of_their_shape() {
        let base = Pad {
            number: "1".into(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            at: Point::mm(1.0, 2.0),
            angle: 30.0,
            size: (mm(2.0), mm(1.0)),
            offset: Point::ZERO,
            drill: None,
            layers: Default::default(),
            net: NetId(1),
            function: None,
            mask_margin: None,
            paste_margin: None,
            paste_ratio: None,
            clearance: None,
            src: None,
        };
        let cases = [
            (PadShape::Rect, 2.0),
            (PadShape::Oval, 1.0 + PI / 4.0),
            (PadShape::RoundRect { ratio: 0.25 }, 2.0 - (4.0 - PI) / 16.0),
            (
                PadShape::Trapezoid {
                    delta: Point::mm(0.0, 0.4),
                },
                2.0,
            ),
            (
                PadShape::Chamfered {
                    ratio: 0.2,
                    round: 0.0,
                    corners: [true, false, false, true],
                },
                2.0 - 0.04,
            ),
        ];
        let fp = crate::testing::part("U1", Point::mm(10.0, 10.0), vec![]);
        for (shape, exact) in cases {
            let mut rings = vec![];
            let name = format!("{shape:?}");
            pad(&fp, &Pad { shape, ..base.clone() }, &mut rings);
            let got = area_mm2(&rings);
            assert!((got - exact).abs() < 2e-3, "{name}: {got}, not {exact}");
        }
    }
}
