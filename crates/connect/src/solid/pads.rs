//! Pads and their holes as solids.

use std::f64::consts::PI;

use ecad_model::*;

use super::{Solid, drawn};

/// The middle of a pad's copper on the board. Its hole may be elsewhere.
pub(crate) fn centre(pad: &Pad, place: &Placement) -> Point {
    place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

pub(crate) fn hole(pad: &Pad, place: &Placement) -> Option<Solid> {
    let (width, height) = pad.drill?;
    Some(slot(place.apply(pad.at), pad.angle, (width, height)))
}

pub(crate) fn copper(pad: &Pad, place: &Placement) -> Vec<Solid> {
    let middle = centre(pad, place);
    let (width, height) = pad.size;
    let short = width.min(height);
    let on_board = |ring: Vec<Point>| ring.into_iter().map(|p| p.rotated(pad.angle) + middle).collect();
    // A box of the pad's size, drawn with a round pen.
    let boxed = |corner: f64| {
        let inner = |side: Nm| (side as f64 / 2.0 - corner).max(0.0).round() as Nm;
        let half = Point::new(inner(width), inner(height));
        Solid::area(vec![on_board(drawn::corners(-half, half).to_vec())], corner)
    };
    match &pad.shape {
        PadShape::Circle => vec![Solid::disc(middle, width as f64 / 2.0)],
        PadShape::Rect => vec![boxed(0.0)],
        PadShape::Oval => vec![slot(middle, pad.angle, pad.size)],
        PadShape::RoundRect { ratio } => vec![boxed(ratio.clamp(0.0, 0.5) * short as f64)],
        PadShape::Trapezoid { delta } => {
            let (w, h, dx, dy) = (width / 2, height / 2, delta.x / 2, delta.y / 2);
            let ring = [
                (-w - dy, h + dx),
                (w + dy, h - dx),
                (w - dy, -h + dx),
                (-w + dy, -h - dx),
            ];
            let ring = ring.map(|(x, y)| Point::new(x, y)).to_vec();
            vec![Solid::area(vec![on_board(ring)], 0.0)]
        }
        PadShape::Chamfered { ratio, round, corners } => {
            let size = (width as f64, height as f64);
            vec![Solid::area(
                vec![on_board(chamfered(size, *ratio, *round, *corners))],
                0.0,
            )]
        }
        PadShape::Custom { rect, parts } => {
            let mut out = vec![if *rect {
                boxed(0.0)
            } else {
                Solid::disc(middle, width as f64 / 2.0)
            }];
            let here = Placement {
                at: middle,
                angle: pad.angle,
            };
            parts.iter().for_each(|part| drawn::shape(part, &here, &mut out));
            out
        }
    }
}

/// A line as wide as the shorter side.
fn slot(middle: Point, angle: f64, (width, height): (Nm, Nm)) -> Solid {
    let short = width.min(height);
    let reach = Point::new((width - short) / 2, (height - short) / 2).rotated(angle);
    Solid::line(middle - reach, middle + reach, short as f64 / 2.0)
}

/// A box about the origin with some corners cut and the others rounded, clockwise from the top left.
fn chamfered((width, height): (f64, f64), ratio: f64, round: f64, cut: [bool; 4]) -> Vec<Point> {
    const STEPS: usize = 16;
    let short = width.min(height);
    let at = |x: f64, y: f64| Point::new(x.round() as Nm, y.round() as Nm);
    let mut ring = Vec::new();
    for (i, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let size = short * if cut[i] { ratio } else { round };
        let middle = (x * (width / 2.0 - size), y * (height / 2.0 - size));
        // The corner's curve, or only the two ends of it when it is cut straight.
        let steps = if cut[i] || size == 0.0 { 1 } else { STEPS };
        ring.extend((0..=steps).map(|k| {
            let angle = PI + (i as f64 + k as f64 / steps as f64) * PI / 2.0;
            at(middle.0 + size * angle.cos(), middle.1 + size * angle.sin())
        }));
    }
    ring.dedup();
    ring
}
