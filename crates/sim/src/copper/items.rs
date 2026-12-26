//! The copper of tracks, vias, drawn shapes and pads.

use ecad_model::{Fill, Footprint, LayerId, Pad, PadShape, Point, Shape, ShapeKind, Track, TrackShape, Via};
use i_overlay::core::fill_rule::FillRule;

use super::Outlines;
use super::curves::{at, bezier, circle, rounded, rounded_box};
use super::joining::{cut, pieces};
use super::strokes::{arc_stroke, capsule, stroke};

pub(super) fn track(t: &Track, out: &mut Outlines) {
    match &t.shape {
        TrackShape::Line { start, end } => out.push(capsule(*start, *end, t.width as f64)),
        TrackShape::Arc(a) => arc_stroke(a, t.width as f64, out),
    }
}

pub(crate) fn via_pad(v: &Via, layer: LayerId) -> Vec<Point> {
    circle(v.at, v.size_on(layer) as f64 / 2.0)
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
