//! The copper, openings and holes of pads.

use std::f64::consts::PI;

use ecad_model::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay::Overlay, overlay_rule::OverlayRule},
    i_float::int::point::IntPoint,
    mesh::int::{outline::offset::IntOutlineOffset, style::IntOutlineStyle},
};

use super::{Solid, TOLERANCE, at, edges, shape};

/// The copper, mask opening or paste of a pad, `grow` larger on each side.
pub(crate) fn pad(pad: &Pad, place: &Placement, grow: (Nm, Nm)) -> Vec<Solid> {
    let c = pad_centre(pad, place);
    let (w, h) = (pad.size.0 as f64 / 2.0, pad.size.1 as f64 / 2.0);
    let (gx, gy) = (grow.0 as f64, grow.1 as f64);
    let half = ((w + gx).max(0.0), (h + gy).max(0.0));
    if half.0 == 0.0 || half.1 == 0.0 {
        return vec![];
    }
    let is_drawn = matches!(
        pad.shape,
        PadShape::Trapezoid { .. } | PadShape::Chamfered { .. } | PadShape::Custom { .. }
    );
    if gx < 0.0 && is_drawn {
        return shrunk(&self::pad(pad, place, (0, 0)), -grow.0);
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
    match &pad.shape {
        PadShape::Circle => vec![Solid::disc(c, half.0)],
        PadShape::Rect => rounded(0.0),
        PadShape::Oval => rounded(short),
        PadShape::RoundRect { ratio } => rounded(ratio * w.min(h) * 2.0 + gx),
        PadShape::Trapezoid { delta } => grown(turned(trapezoid(w, h, *delta)), gx),
        PadShape::Chamfered { ratio, round, corners } => {
            let side = w.min(h) * 2.0;
            grown(turned(chamfered(w, h, ratio * side, round * side, corners)), gx)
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
                wider.width += 2 * grow.0;
                shape(&wider, &here, &mut out);
            }
            out
        }
    }
}

/// The middle of a pad's copper, which its hole need not share.
pub(crate) fn pad_centre(pad: &Pad, place: &Placement) -> Point {
    place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

/// The hole of a pad, round or long.
pub(crate) fn pad_hole(pad: &Pad, place: &Placement) -> Option<Solid> {
    let (w, h) = pad.drill?;
    let half = (w as f64 / 2.0, h as f64 / 2.0);
    Some(Solid::Box {
        c: place.apply(pad.at),
        half,
        r: half.0.min(half.1),
        angle: pad.angle,
    })
}

/// What is left of some solids once their edge moves in by this much.
fn shrunk(solids: &[Solid], by: Nm) -> Vec<Solid> {
    let ring = |points: Vec<Point>| -> Vec<IntPoint<i64>> {
        let forward = edges(&points)
            .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
            .sum::<f64>()
            > 0.0;
        let points = points.into_iter().map(|p| IntPoint::new(p.x, p.y));
        if forward {
            points.collect()
        } else {
            points.rev().collect()
        }
    };
    let rings: Vec<_> = solids.iter().flat_map(|s| s.outline(TOLERANCE)).map(ring).collect();
    let whole = Overlay::from_subj(&rings).overlay(OverlayRule::Subject, FillRule::NonZero);
    let whole: Vec<_> = whole.into_iter().flatten().collect();
    let left = whole.outline(&IntOutlineStyle::new(-by)).unwrap_or_default();
    let points = |ring: Vec<IntPoint<i64>>| ring.iter().map(|p| Point::new(p.x, p.y)).collect();
    let area = |rings: Vec<_>| Solid::Poly(rings.into_iter().map(points).collect());
    left.into_iter().map(area).collect()
}

/// An outline made wider by drawing a round line along its edge.
fn grown(ring: Vec<Point>, by: f64) -> Vec<Solid> {
    let mut out: Vec<_> = if by > 0.0 {
        edges(&ring).map(|(a, b)| Solid::Line { a, b, r: by }).collect()
    } else {
        vec![]
    };
    out.push(Solid::Poly(vec![ring]));
    out
}

/// `w` and `h` are half the size of the pad, here and below.
fn trapezoid(w: f64, h: f64, delta: Point) -> Vec<Point> {
    let (dx, dy) = (delta.x as f64 / 2.0, delta.y as f64 / 2.0);
    let ring = [
        (-w - dy, h + dx),
        (w + dy, h - dx),
        (w - dy, -h + dx),
        (-w + dy, -h - dx),
    ];
    ring.map(|(x, y)| at(Point::ZERO, x, y)).to_vec()
}

/// A box with some corners `cut` off and the rest rounded by `r`.
fn chamfered(w: f64, h: f64, cut: f64, r: f64, corners: &[bool]) -> Vec<Point> {
    let mut ring = vec![];
    let ways = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (i, (&chamfer, (x, y))) in corners.iter().zip(ways).enumerate() {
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
    ring
}
