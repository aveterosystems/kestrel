//! Pads and their holes.
//!
//! Ported from `PAD::TransformShapeToPolygon`, `PAD::TransformHoleToPolygon` and
//! `PAD::MergePrimitivesAsPolygon` in KiCad's `pcbnew/pad.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, Nm, Pad, PadShape, Placement, Point, Shape};

use super::drawing_outline;
use crate::outline::{BoxShape, Ring, TOLERANCE, circle, grown_box, grown_trapezoid, line_stroke};
use crate::region::{Corner, Region, turned_out};

/// Small pads look poor with fewer lines to a circle than this.
const FEWEST: usize = 16;

/// The middle of the pad's copper on the board, which need not be where its hole is.
pub(crate) fn pad_middle(footprint: &Footprint, pad: &Pad) -> Point {
    footprint.place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

/// The pad's copper grown by `grow`, about its own middle and not yet turned.
pub(crate) fn upright_outline(pad: &Pad, grow: Nm) -> Vec<Ring> {
    let (w, h) = pad.size;
    let short = w.min(h) as f64;
    let boxed = |radius: f64, cuts| {
        let shape = BoxShape {
            size: pad.size,
            radius: radius.round() as Nm,
            cuts,
        };
        grown_box(&shape, grow)
    };
    let ring = match &pad.shape {
        PadShape::Circle => circle(Point::ZERO, (w / 2 + grow) as f64, FEWEST),
        PadShape::Oval => {
            let half = (w / 2).min(h / 2);
            let end = Point::new(w / 2 - half, h / 2 - half);
            line_stroke(-end, end, (half + grow) as f64, FEWEST)
        }
        PadShape::Rect => boxed(0.0, [0; 4]),
        PadShape::RoundRect { ratio } => boxed(ratio * short, [0; 4]),
        PadShape::Trapezoid { delta } => grown_trapezoid(pad.size, *delta, grow),
        PadShape::Chamfered { ratio, round, corners } => {
            let cut = (ratio * short).round() as Nm;
            boxed(round * short, corners.map(|c| if c { cut } else { 0 }))
        }
        PadShape::Custom { rect, parts } => return custom_outline(pad.size, *rect, parts, grow),
    };
    turned_out([ring])
}

fn custom_outline((w, h): (Nm, Nm), rect: bool, parts: &[Shape], grow: Nm) -> Vec<Ring> {
    let anchor = if rect {
        let shape = BoxShape {
            size: (w, h),
            radius: 0,
            cuts: [0; 4],
        };
        grown_box(&shape, 0)
    } else {
        circle(Point::ZERO, (w / 2) as f64, 0)
    };
    let mut rings = turned_out([anchor]);
    for part in parts {
        rings.extend(drawing_outline(part, &Placement::default(), 0, false));
    }
    Region::union(&rings)
        .grown(grow + TOLERANCE, Corner::Round, TOLERANCE)
        .rings
}

/// The pad's copper on the board, grown by `grow`.
pub(crate) fn pad_outline(footprint: &Footprint, pad: &Pad, grow: Nm) -> Vec<Ring> {
    let middle = pad_middle(footprint, pad);
    let mut rings = upright_outline(pad, grow);
    for p in rings.iter_mut().flatten() {
        *p = p.rotated(pad.angle) + middle;
    }
    rings
}

/// The pad's hole on the board, grown by `grow`.
pub(crate) fn hole_outline(footprint: &Footprint, pad: &Pad, grow: Nm) -> Vec<Ring> {
    let Some((w, h)) = pad.drill.filter(|&(w, h)| w > 0 && h > 0) else {
        return Vec::new();
    };
    let middle = footprint.place.apply(pad.at);
    let half = (w / 2).min(h / 2);
    let end = Point::new(w / 2 - half, h / 2 - half).rotated(pad.angle);
    turned_out([line_stroke(middle - end, middle + end, (half + grow) as f64, 0)])
}
