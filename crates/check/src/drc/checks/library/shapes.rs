//! Whether two footprints have the same drawings.

use ecad_model::{Board, Footprint, LayerKind, Point, Rect, Shape, ShapeKind};

use super::pairs::{are_close, is_same_outline, pair_up};

pub(super) fn are_alike(board: &Board, own: &Footprint, library: &Footprint) -> bool {
    let is_copper = |shape: &Shape| {
        let layer = board.layers.get(shape.layer.0 as usize);
        layer.is_some_and(|layer| matches!(layer.kind, LayerKind::Copper(_)))
    };
    pair_up(&drawn(own), &drawn(library), |a, b| {
        // The width of a line only counts where it is copper.
        (a.layer, a.fill) == (b.layer, b.fill)
            && (!is_copper(a) || (a.width, a.style) == (b.width, b.style))
            && is_same_kind(&a.kind, &b.kind)
    })
}

/// The shapes that are drawings of their own. Those of text boxes, tables and dimensions share their place in
/// the file with a text or with each other, and the opening in the mask over a drawing follows it.
fn drawn(footprint: &Footprint) -> Vec<&Shape> {
    let shapes = &footprint.shapes;
    let is_of_text = |shape: &Shape| footprint.texts.iter().any(|text| text.src == shape.src);
    let is_first = |n: usize| n == 0 || shapes[n - 1].src != shapes[n].src;
    let is_many = |n: usize| {
        let next = shapes.get(n + 1).filter(|next| next.src == shapes[n].src);
        next.is_some_and(|next| next.layer == shapes[n].layer)
    };
    let own = shapes.iter().enumerate();
    own.filter(|&(n, shape)| is_first(n) && !is_many(n) && !is_of_text(shape))
        .map(|(_, shape)| shape)
        .collect()
}

/// How far the middle of an arc may be off, which is worked out from its other points.
const ARC_CLOSE: f64 = 500.0;

pub(super) fn is_same_kind(own: &ShapeKind, library: &ShapeKind) -> bool {
    if let (Some((a, a_radius)), Some((b, b_radius))) = (as_box(own), as_box(library)) {
        return a_radius == b_radius && are_close(a.min, b.min) && are_close(a.max, b.max);
    }
    match (own, library) {
        (ShapeKind::Line { start: a, end: b }, ShapeKind::Line { start: c, end: d }) => {
            (are_close(*a, *c) && are_close(*b, *d)) || (are_close(*a, *d) && are_close(*b, *c))
        }
        (ShapeKind::Arc(a), ShapeKind::Arc(b)) => {
            are_close(a.start, b.start) && are_close(a.end, b.end) && a.mid.distance(b.mid) <= ARC_CLOSE
        }
        (ShapeKind::Circle { centre: a, radius: r }, ShapeKind::Circle { centre: b, radius: s }) => {
            are_close(*a, *b) && are_close(Point::new(*r, 0), Point::new(*s, 0))
        }
        (ShapeKind::Bezier(a), ShapeKind::Bezier(b)) => a.iter().zip(b).all(|(a, b)| are_close(*a, *b)),
        (ShapeKind::Polygon(a), ShapeKind::Polygon(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same_outline(a, b))
        }
        _ => false,
    }
}

/// An upright box and the radius of its corners. A box that was turned and turned back is kept as an outline.
fn as_box(kind: &ShapeKind) -> Option<(Rect, i64)> {
    let around = |corners: &[Point]| {
        let mut bounds = Rect::EMPTY;
        corners.iter().for_each(|&corner| bounds.add(corner));
        bounds
    };
    match kind {
        ShapeKind::Rect { a, b, radius } => Some((around(&[*a, *b]), *radius)),
        ShapeKind::Polygon(rings) => {
            let [ring] = &rings[..] else { return None };
            let [a, b, c, d] = ring[..] else { return None };
            let level = |a: Point, b: Point| are_close(Point::new(0, a.y), Point::new(0, b.y));
            let upright = |a: Point, b: Point| are_close(Point::new(a.x, 0), Point::new(b.x, 0));
            let is_box = (level(a, b) && upright(b, c) && level(c, d) && upright(d, a))
                || (upright(a, b) && level(b, c) && upright(c, d) && level(d, a));
            is_box.then(|| (around(ring), 0))
        }
        _ => None,
    }
}
