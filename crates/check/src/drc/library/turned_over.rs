//! The footprint of a library as it is on the bottom of a board.
//!
//! Ported from `FOOTPRINT::Flip` in KiCad's `pcbnew/footprint.cpp` and `PAD::Flip` in `pcbnew/pad.cpp`.
//! Copyright (C) 2017 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Arc3, Board, Footprint, LayerId, LayerSet, Pad, PadShape, Point, Shape, ShapeKind, Zone};

/// Only what is compared is turned over, which leaves out texts and models.
pub(super) fn turned_over(footprint: &Footprint, board: &Board) -> Footprint {
    let mut turned = footprint.clone();
    turned.pads.iter_mut().for_each(|pad| turn_pad(pad, board));
    turned.shapes.retain(|shape| opposite(shape.layer, board).is_some());
    turned.shapes.iter_mut().for_each(|shape| turn_shape(shape, board));
    turned
        .zones
        .iter_mut()
        .for_each(|zone| turn_zone(Arc::make_mut(zone), board));
    turned
}

fn over(p: Point) -> Point {
    Point::new(p.x, -p.y)
}

/// `None` for a layer whose other side the board does not have, so that nothing in its file is on it.
fn opposite(layer: LayerId, board: &Board) -> Option<LayerId> {
    let other = board.opposite(layer);
    let name = |layer: LayerId| board.layers.get(layer.0 as usize).map_or("", |layer| &layer.name);
    let has_sides = name(layer).starts_with("F.") || name(layer).starts_with("B.");
    (other != layer || !has_sides).then_some(other)
}

fn other_side(layers: LayerSet, board: &Board) -> LayerSet {
    layers.iter().filter_map(|layer| opposite(layer, board)).collect()
}

fn turn_pad(pad: &mut Pad, board: &Board) {
    pad.at = over(pad.at);
    pad.angle = -pad.angle;
    pad.offset = over(pad.offset);
    pad.layers = other_side(pad.layers, board);
    turn_pad_shape(&mut pad.shape, board);
    for look in &mut pad.others {
        look.layers = other_side(look.layers, board);
        look.offset = over(look.offset);
        turn_pad_shape(&mut look.shape, board);
    }
}

fn turn_pad_shape(shape: &mut PadShape, board: &Board) {
    match shape {
        PadShape::Trapezoid { delta } => *delta = over(*delta),
        PadShape::Chamfered { corners, .. } => corners.reverse(),
        PadShape::Custom { parts, .. } => parts.iter_mut().for_each(|part| turn_shape(part, board)),
        PadShape::Circle | PadShape::Rect | PadShape::Oval | PadShape::RoundRect { .. } => {}
    }
}

fn turn_shape(shape: &mut Shape, board: &Board) {
    shape.layer = opposite(shape.layer, board).unwrap_or(shape.layer);
    match &mut shape.kind {
        ShapeKind::Line { start: a, end: b } | ShapeKind::Rect { a, b, .. } => (*a, *b) = (over(*a), over(*b)),
        // The other way round, so that arcs still run clockwise.
        ShapeKind::Arc(arc) => {
            *arc = Arc3 {
                start: over(arc.end),
                mid: over(arc.mid),
                end: over(arc.start),
            }
        }
        ShapeKind::Circle { centre, .. } => *centre = over(*centre),
        ShapeKind::Polygon(rings) => rings.iter_mut().flatten().for_each(|p| *p = over(*p)),
        ShapeKind::Bezier(points) => points.iter_mut().for_each(|p| *p = over(*p)),
    }
}

fn turn_zone(zone: &mut Zone, board: &Board) {
    zone.layers = other_side(zone.layers, board);
    zone.outline.iter_mut().flatten().for_each(|p| *p = over(*p));
}
