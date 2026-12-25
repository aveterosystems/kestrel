//! Whether the legs of a 3D model sit on the pads.
//!
//! A leg is what comes near the board or goes through it: a corner of the model just above the board or below its
//! surface, or a face that rests on it, as large flat legs have no corner over their pad.

use std::collections::HashMap;

use ecad_model::{Footprint, Pad, PadKind, PadShape, Point, to_mm};

use super::pins::numbers;
use crate::TOP_COPPER;

/// A triangle of a model, in millimetres from the origin of its footprint, with y down and z up from the board.
pub type Triangle = [[f32; 3]; 3];

/// How high a corner may be above the board to belong to a leg, in millimetres.
const NEAR: f32 = 0.12;
/// How high a face may be to rest on the board.
const RESTS: f32 = 0.05;
/// How far a corner may lie outside its pad.
const SLACK: f64 = 0.05;

/// How many of the pads have a leg on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Legs {
    pub on: usize,
    pub of: usize,
}

/// Counts the numbered pads that a leg of the model sits on, with the model turned by so many quarters.
pub fn legs(footprint: &Footprint, model: &[Triangle], turn: u8) -> Legs {
    let (mut near, mut flat) = (Vec::new(), Vec::new());
    for triangle in model {
        let corners = triangle.map(|[x, y, _]| quarter([x as f64, y as f64], turn));
        let heights = triangle.map(|corner| corner[2]);
        near.extend(
            corners
                .iter()
                .zip(heights)
                .filter(|(_, z)| *z < NEAR)
                .map(|(corner, _)| *corner),
        );
        if heights.iter().all(|z| *z < RESTS) {
            flat.push(corners);
        }
    }
    let wanted = numbers(footprint);
    let mut on: HashMap<&str, bool> = HashMap::new();
    let pads = footprint
        .pads
        .iter()
        .filter(|pad| pad.layers.contains(TOP_COPPER) && wanted.contains(&&*pad.number));
    for pad in pads {
        let known = on.entry(&pad.number).or_default();
        *known = *known || has_leg(pad, &near, &flat);
    }
    Legs {
        on: on.values().filter(|on| **on).count(),
        of: on.len(),
    }
}

/// Offset and angles for a model that stands as if turned by so many quarters about the origin of its footprint.
pub fn turned(offset: [f64; 3], rotate: [f64; 3], turn: u8) -> ([f64; 3], [f64; 3]) {
    // Offsets have y up, where the same turn goes the other way.
    let [x, y] = quarter([offset[0], -offset[1]], turn);
    let z = (rotate[2] + 90.0 * turn as f64).rem_euclid(360.0);
    ([x, -y, offset[2]], [rotate[0], rotate[1], z])
}

/// Turned clockwise as seen from above, with y down.
fn quarter([x, y]: [f64; 2], turn: u8) -> [f64; 2] {
    match turn % 4 {
        0 => [x, y],
        1 => [-y, x],
        2 => [-x, -y],
        _ => [y, -x],
    }
}

fn has_leg(pad: &Pad, near: &[[f64; 2]], flat: &[[[f64; 2]; 3]]) -> bool {
    let (middle, [half_x, half_y]) = extent(pad);
    let (sin, cos) = pad.angle.to_radians().sin_cos();
    let is_on = |[x, y]: &[f64; 2]| {
        let (x, y) = (x - middle[0], y - middle[1]);
        (x * cos - y * sin).abs() <= half_x + SLACK && (x * sin + y * cos).abs() <= half_y + SLACK
    };
    if near.iter().any(is_on) {
        return true;
    }
    let steps = [0.0, -0.7, 0.7];
    let points = steps.iter().flat_map(|u| steps.map(|v| (u * half_x, v * half_y)));
    let mut points = points.map(|(u, v)| [middle[0] + u * cos + v * sin, middle[1] - u * sin + v * cos]);
    points.any(|point| flat.iter().any(|triangle| covers(triangle, point)))
}

/// The middle of the copper of a pad, and half its size along its own sides.
fn extent(pad: &Pad) -> ([f64; 2], [f64; 2]) {
    let mut low = Point::new(-pad.size.0 / 2, -pad.size.1 / 2);
    let mut high = -low;
    if let PadShape::Custom { parts, .. } = &pad.shape {
        for part in parts {
            part.kind.clone().each_point(|point| {
                low = Point::new(low.x.min(point.x), low.y.min(point.y));
                high = Point::new(high.x.max(point.x), high.y.max(point.y));
            });
        }
    }
    let middle = Point::new((low.x + high.x) / 2, (low.y + high.y) / 2);
    let middle = pad.at + (pad.offset + middle).rotated(pad.angle);
    // A hole may be larger than the copper drawn around it.
    let hole = pad.drill.filter(|_| pad.kind != PadKind::Smd).unwrap_or_default();
    let half = |copper, hole: i64| to_mm(i64::max(copper, hole)) / 2.0;
    (
        [to_mm(middle.x), to_mm(middle.y)],
        [half(high.x - low.x, hole.0), half(high.y - low.y, hole.1)],
    )
}

fn covers(triangle: &[[f64; 2]; 3], [x, y]: [f64; 2]) -> bool {
    let side = |n: usize| {
        let ([ax, ay], [bx, by]) = (triangle[n], triangle[(n + 1) % 3]);
        (bx - ax) * (y - ay) - (by - ay) * (x - ax)
    };
    let sides = [side(0), side(1), side(2)];
    // One seen from its edge covers nothing.
    let is_flat = sides.iter().sum::<f64>().abs() > 1e-9;
    is_flat && (sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0))
}
