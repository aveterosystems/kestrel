//! The footprint of a part on a small board of its own.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{
    Board, Fill, Footprint, LayerKind, LineStyle, Net, NetId, Nm, PadShape, Placement, Point, Rect, Shape, ShapeKind,
    mm,
};

use super::{Joined, extent};
use crate::{OUTLINE, plain_layers};

/// How far the small board reaches past the footprint.
pub const BOARD_MARGIN: Nm = 900_000;

/// A small board with only this part. Pads without a pin are added to what is joined.
pub(super) fn board(footprint: &Footprint, joined: &mut Vec<Joined>) -> Board {
    let mut footprint = footprint.clone();
    footprint.place = Placement {
        at: Point::ZERO,
        angle: 0.0,
    };
    // A part in a library has no reference yet, and what stands for it would only take room.
    footprint
        .properties
        .iter_mut()
        .for_each(|property| property.text = None);
    let stands_for_one = |text: &str| text == "REF**" || text.contains("${REFERENCE}");
    footprint.texts.retain(|text| !stands_for_one(&text.text));
    let mut nets: HashMap<Arc<str>, usize> = HashMap::new();
    for (n, pins) in joined.iter().enumerate() {
        nets.extend(pins.numbers.iter().map(|number| (number.clone(), n)));
    }
    for pad in &mut footprint.pads {
        pad.net = NetId::NONE;
        if pad.number.is_empty() {
            continue;
        }
        let at = *nets.entry(pad.number.clone()).or_insert_with(|| {
            joined.push(Joined {
                names: vec![],
                numbers: vec![pad.number.clone()],
                on_sheet: None,
                has_pad: true,
            });
            joined.len() - 1
        });
        joined[at].has_pad = true;
        pad.net = NetId(at as u32 + 1);
    }
    let area = extent_of(&footprint).grown(BOARD_MARGIN);
    let side = (area.max.x - area.min.x).min(area.max.y - area.min.y);
    let outline = Shape {
        kind: ShapeKind::Rect {
            a: area.min,
            b: area.max,
            radius: (side / 6).min(mm(0.8)),
        },
        width: mm(0.05),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: OUTLINE,
        net: NetId::NONE,
        src: None,
    };
    let names = joined
        .iter()
        .map(|pins| pins.names.first().cloned().unwrap_or_default());
    let nets = std::iter::once(Arc::default())
        .chain(names)
        .map(|name| Net { name, class: 0 });
    let long = (area.max.x - area.min.x).max(area.max.y - area.min.y);
    Board {
        // A small part would look lost on a board of the usual thickness.
        thickness: mm(1.6).min(long / 8),
        layers: Arc::new(plain_layers()),
        nets: Arc::new(nets.collect()),
        classes: Arc::new(vec![Default::default()]),
        shapes: Arc::new(vec![outline]),
        footprints: Arc::new(vec![Arc::new(footprint)]),
        ..Default::default()
    }
}

/// How large the part is: the outline of its body where the footprint has one, and otherwise its pads.
pub fn body_size(footprint: &Footprint) -> (Nm, Nm) {
    let layers = plain_layers();
    let is_body = |shape: &&Shape| {
        layers
            .get(shape.layer.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Fab)
    };
    let body = footprint
        .shapes
        .iter()
        .filter(is_body)
        .map(|shape| extent(&shape.kind))
        .fold(Rect::EMPTY, Rect::union);
    let area = if body.is_empty() { extent_of(footprint) } else { body };
    let size = area.max - area.min;
    (size.x.max(0), size.y.max(0))
}

/// The box around the pads and the drawings of a footprint that stands at the origin.
fn extent_of(footprint: &Footprint) -> Rect {
    let pads = footprint.pads.iter().map(|pad| {
        let half = Point::new(pad.size.0 / 2, pad.size.1 / 2);
        let mut area = Rect::around([-half, half]);
        if let PadShape::Custom { parts, .. } = &pad.shape {
            area = parts.iter().map(|part| extent(&part.kind)).fold(area, Rect::union);
        }
        let corners = [
            area.min,
            area.max,
            Point::new(area.min.x, area.max.y),
            Point::new(area.max.x, area.min.y),
        ];
        Rect::around(corners.map(|corner| pad.at + (corner + pad.offset).rotated(pad.angle)))
    });
    let shapes = footprint.shapes.iter().map(|shape| extent(&shape.kind));
    let area = pads.chain(shapes).fold(Rect::EMPTY, Rect::union);
    if area.is_empty() {
        Rect::around([Point::ZERO])
    } else {
        area
    }
}
