//! The shapes of pads and their holes.
//!
//! Ported from `PAD::BuildEffectiveShapes` in KiCad's `pcbnew/pad.cpp` and
//! `TransformRoundChamferedRectToPolygon` in `libs/kimath/src/convert_basic_shapes_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Pad, PadShape, Placement, Point, Rect};

use super::items::{corners, drawing};
use super::{Core, Part};

/// How many lines a rounded corner of a pad with cut corners is made of.
const CORNER_STEPS: usize = 24;

/// The copper of a pad, or its opening in the mask when it is `grown` by the margin. For a pad that
/// differs by layer, ask for the one layer with [`Pad::on`].
pub fn pad(pad: &Pad, place: &Placement, grown: Nm) -> Vec<Part> {
    let centre = pad_centre(pad, place);
    let own = Placement {
        at: centre,
        angle: pad.angle,
    };
    let (w, h) = pad.size;
    let short = w.min(h);
    let grow = grown as f64;
    let turned = |points: Vec<Point>| points.into_iter().map(|p| own.apply(p)).collect::<Vec<_>>();
    match &pad.shape {
        PadShape::Circle => vec![Part::new(Core::Point(centre), (w as f64 / 2.0 + grow).max(0.0))],
        PadShape::Oval => vec![oval(&own, w, h, grown)],
        PadShape::Rect => vec![box_part(&own, w, h, 0.0, grown)],
        PadShape::RoundRect { ratio } => vec![box_part(&own, w, h, ratio.clamp(0.0, 0.5) * short as f64, grown)],
        PadShape::Trapezoid { delta } => vec![Part::area(vec![turned(trapezoid(w, h, *delta))], grow.max(0.0))],
        PadShape::Chamfered { ratio, round, corners } => {
            let ring = chamfered(w, h, ratio * short as f64, round * short as f64, corners);
            vec![Part::area(vec![turned(ring)], grow.max(0.0))]
        }
        PadShape::Custom { rect, parts } => {
            let anchor = match rect {
                true => box_part(&own, w, h, 0.0, grown),
                false => Part::new(Core::Point(centre), (w as f64 / 2.0 + grow).max(0.0)),
            };
            let parts = parts.iter().flat_map(|p| drawing(p, &own));
            let wider = parts.map(|p| Part::new(p.core, (p.radius + grow).max(0.0)));
            std::iter::once(anchor).chain(wider).collect()
        }
    }
}

/// The middle of its copper, which need not be over its hole.
pub fn pad_centre(pad: &Pad, place: &Placement) -> Point {
    place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

pub fn hole(pad: &Pad, place: &Placement) -> Option<Part> {
    let (w, h) = pad.drill?;
    let own = Placement {
        at: place.apply(pad.at),
        angle: pad.angle,
    };
    Some(oval(&own, w, h, 0))
}

fn oval(own: &Placement, w: Nm, h: Nm, grown: Nm) -> Part {
    let reach = Point::new((w - h).max(0) / 2, (h - w).max(0) / 2);
    let radius = (w.min(h) as f64 / 2.0 + grown as f64).max(0.0);
    let core = match reach {
        Point::ZERO => Core::Point(own.at),
        _ => Core::Line(own.apply(-reach), own.apply(reach)),
    };
    Part::new(core, radius)
}

/// A box with rounded corners. Growing it rounds sharp corners as well, as a margin does.
fn box_part(own: &Placement, w: Nm, h: Nm, round: f64, grown: Nm) -> Part {
    // A box that shrinks keeps its sharp corners.
    let (shrink, grow) = (grown.min(0), grown.max(0));
    let inset = round.round() as Nm;
    let half = Point::new((w / 2 + shrink - inset).max(0), (h / 2 + shrink - inset).max(0));
    let ring = corners(&Rect { min: -half, max: half }).map(|p| own.apply(p));
    Part::area(vec![ring.to_vec()], round + grow as f64)
}

fn trapezoid(w: Nm, h: Nm, delta: Point) -> Vec<Point> {
    let (w, h, dx, dy) = (w / 2, h / 2, delta.x / 2, delta.y / 2);
    vec![
        Point::new(-w - dy, h + dx),
        Point::new(w + dy, h - dx),
        Point::new(w - dy, -h + dx),
        Point::new(-w + dy, -h - dx),
    ]
}

/// A box where each corner is cut off or rounded, from the top left and then clockwise.
fn chamfered(w: Nm, h: Nm, cut: f64, round: f64, which: &[bool; 4]) -> Vec<Point> {
    let (w, h) = (w as f64 / 2.0, h as f64 / 2.0);
    let point = |x: f64, y: f64| Point::new(x.round() as Nm, y.round() as Nm);
    let mut ring = Vec::new();
    let signs = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (n, (&is_cut, (x, y))) in which.iter().zip(signs).enumerate() {
        if is_cut {
            let (beside, below) = (point(x * w, y * (h - cut)), point(x * (w - cut), y * h));
            ring.extend(if n % 2 == 0 { [beside, below] } else { [below, beside] });
            continue;
        }
        let quarter = std::f64::consts::FRAC_PI_2;
        let from = std::f64::consts::PI + n as f64 * quarter;
        let steps = if round > 0.0 { CORNER_STEPS } else { 0 };
        ring.extend((0..=steps).map(|step| {
            let (sin, cos) = (from + quarter * step as f64 / CORNER_STEPS as f64).sin_cos();
            point(x * (w - round) + round * cos, y * (h - round) + round * sin)
        }));
    }
    ring
}
