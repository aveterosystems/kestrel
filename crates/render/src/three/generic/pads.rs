//! A footprint's pads and courtyard as a model sees them: in millimetres from the footprint's origin, with y
//! pointing up, the way [`place`](crate::three::parts::place) turns a model with no offset onto the board.

use std::sync::Arc;

use ecad_model::{Footprint, Layer, LayerKind, PadKind, Point, ShapeKind, Side, to_mm};

/// A pad's copper, as a box.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pad {
    pub number: Arc<str>,
    pub at: [f64; 2],
    pub half: [f64; 2],
    pub hole: bool,
}

/// The pads a package could stand on: those with a number and copper.
pub(super) fn pads(footprint: &Footprint) -> Vec<Pad> {
    let turn = footprint.place.angle;
    let numbered = footprint
        .pads
        .iter()
        .filter(|p| !p.number.is_empty() && p.kind != PadKind::Unplated);
    numbered
        .map(|pad| {
            let (w, h) = (to_mm(pad.size.0), to_mm(pad.size.1));
            let (w, h) = custom_reach(pad).unwrap_or((w, h));
            let angle = (pad.angle - turn).to_radians();
            let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
            Pad {
                number: pad.number.clone(),
                at: seen(footprint, pad.at),
                half: [(w * cos + h * sin) / 2.0, (w * sin + h * cos) / 2.0],
                hole: pad.drill.is_some(),
            }
        })
        .collect()
}

/// The box of the courtyard as a model sees it, `[min, max]`, if the footprint has one.
pub(super) fn courtyard(footprint: &Footprint, layers: &[Layer]) -> Option<[[f64; 2]; 2]> {
    let on_courtyard = |layer: usize| layers.get(layer).is_some_and(|l| l.kind == LayerKind::Courtyard);
    let mut points = vec![];
    for shape in footprint.shapes.iter().filter(|s| on_courtyard(s.layer.0 as usize)) {
        if let ShapeKind::Circle { centre, radius } = shape.kind {
            let r = Point { x: radius, y: radius };
            points.extend([centre - r, centre + r]);
        } else {
            shape.clone().kind.each_point(|p| points.push(*p));
        }
    }
    let seen: Vec<[f64; 2]> = points.into_iter().map(|p| seen(footprint, p)).collect();
    let first = *seen.first()?;
    let grow = |[min, max]: [[f64; 2]; 2], p: [f64; 2]| {
        [
            [min[0].min(p[0]), min[1].min(p[1])],
            [max[0].max(p[0]), max[1].max(p[1])],
        ]
    };
    Some(seen.into_iter().fold([first, first], grow))
}

/// A point of the footprint as a model sees it. A footprint on the bottom is stored turned over already, and
/// `place` turns the model over too, so there y keeps its sign.
fn seen(footprint: &Footprint, p: Point) -> [f64; 2] {
    let y = to_mm(p.y);
    [to_mm(p.x), if footprint.side == Side::Bottom { y } else { -y }]
}

/// How far a custom pad's drawn shapes reach, as its width and height around the anchor.
fn custom_reach(pad: &ecad_model::Pad) -> Option<(f64, f64)> {
    let ecad_model::PadShape::Custom { parts, .. } = &pad.shape else {
        return None;
    };
    let mut reach = [to_mm(pad.size.0) / 2.0, to_mm(pad.size.1) / 2.0];
    for part in parts {
        let wide = to_mm(part.width) / 2.0;
        part.clone().kind.each_point(|p| {
            reach[0] = reach[0].max(to_mm(p.x).abs() + wide);
            reach[1] = reach[1].max(to_mm(p.y).abs() + wide);
        });
    }
    Some((reach[0] * 2.0, reach[1] * 2.0))
}
