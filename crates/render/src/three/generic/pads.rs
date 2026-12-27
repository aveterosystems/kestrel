//! A footprint's pads, courtyard and drawn body as a model sees them: in millimetres from the footprint's origin, with y
//! pointing up, the way [`place`](crate::three::parts::place) turns a model with no offset onto the board.

use std::sync::Arc;

use ecad_model::{Footprint, Layer, LayerKind, PadKind, Point, Shape, ShapeKind, Side, mm, to_mm};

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

/// The holes that belong to no pad with a number: for pegs, screws and wires.
pub(super) fn holes(footprint: &Footprint) -> impl Iterator<Item = [f64; 2]> {
    let bare = |p: &&ecad_model::Pad| p.drill.is_some() && (p.number.is_empty() || p.kind == PadKind::Unplated);
    footprint.pads.iter().filter(bare).map(|p| seen(footprint, p.at))
}

/// The box of the courtyard as a model sees it, `[min, max]`, if the footprint has one.
pub(super) fn courtyard(footprint: &Footprint, layers: &[Layer]) -> Option<[[f64; 2]; 2]> {
    drawn(footprint, layers, LayerKind::Courtyard)
        .map(|s| reach(footprint, s))
        .reduce(union)
}

/// A body as the fabrication layer shows it from above.
pub(super) struct Outline {
    pub min: [f64; 2],
    pub max: [f64; 2],
    /// It is a circle.
    pub round: bool,
}

/// The body drawn on the fabrication layer, if there is one: the rectangle or circle that covers most of what is
/// drawn, as leads are drawn there too, or the box around everything. A smaller circle is only the head of a screw.
/// `whole` always takes everything, for packages whose tab and leads are drawn beside their plastic.
pub(super) fn outline(footprint: &Footprint, layers: &[Layer], whole: bool) -> Option<Outline> {
    let area = |[min, max]: [[f64; 2]; 2]| (max[0] - min[0]) * (max[1] - min[1]);
    let all = || drawn(footprint, layers, LayerKind::Fab);
    let around = all().map(|s| reach(footprint, s)).reduce(union)?;
    let main = all()
        .filter(|s| !whole && matches!(s.kind, ShapeKind::Circle { .. } | ShapeKind::Rect { .. }))
        .map(|s| (reach(footprint, s), matches!(s.kind, ShapeKind::Circle { .. })))
        .filter(|(shape, round)| area(*shape) > area(around) * if *round { 0.7 } else { 0.5 })
        .max_by(|(a, _), (b, _)| area(*a).total_cmp(&area(*b)));
    let ([min, max], round) = main.unwrap_or((around, false));
    Some(Outline { min, max, round })
}

/// The shapes a footprint has on layers of one kind.
fn drawn<'a>(footprint: &'a Footprint, layers: &'a [Layer], kind: LayerKind) -> impl Iterator<Item = &'a Shape> {
    let on = move |layer: usize| layers.get(layer).is_some_and(|l| l.kind == kind);
    footprint.shapes.iter().filter(move |s| on(s.layer.0 as usize))
}

/// The box around the middle of a shape's line, `[min, max]`, as a model sees it.
fn reach(footprint: &Footprint, shape: &Shape) -> [[f64; 2]; 2] {
    let mut points = vec![];
    if let ShapeKind::Circle { centre, radius } = shape.kind {
        let r = Point { x: radius, y: radius };
        points.extend([centre - r, centre + r]);
    } else if let ShapeKind::Arc(arc) = &shape.kind {
        points = arc.flatten(mm(0.01));
    } else {
        shape.clone().kind.each_point(|p| points.push(*p));
    }
    let boxes = points.into_iter().map(|p| [seen(footprint, p); 2]);
    boxes.reduce(union).unwrap_or_default()
}

fn union(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    [
        [a[0][0].min(b[0][0]), a[0][1].min(b[0][1])],
        [a[1][0].max(b[1][0]), a[1][1].max(b[1][1])],
    ]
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
