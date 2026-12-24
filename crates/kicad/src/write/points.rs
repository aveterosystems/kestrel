//! Lists of points: outlines, and whatever else holds places.

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use crate::common::point;
use crate::{Error, Node, length};

/// A place as the list `name`.
pub(super) fn at(name: &str, p: Point) -> String {
    format!("({name} {} {})", length(p.x), length(p.y))
}

/// An outline as a `pts` list.
pub(super) fn pts(points: &[Point]) -> String {
    let corners: Vec<String> = points.iter().map(|&p| at("xy", p)).collect();
    format!("(pts {})", corners.join(" "))
}

/// Changes an outline. Curved sides, which the model has as short lines, stay curved when it moved as a whole.
pub(super) fn change_outline(f: &mut Fragment, node: Node, old: &[Point], new: &[Point]) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    let curved = node.args().any(|p| p.head() == b"arc");
    match Motion::between(old, new).filter(|_| curved) {
        Some(motion) => move_points(f, node, &motion),
        None => f.replace(node, &pts(new)),
    }
}

/// Moves every place in a list and in the lists in it.
pub(super) fn move_points(f: &mut Fragment, list: Node, motion: &Motion) -> Result<(), Error> {
    for n in list.args().filter(|n| n.is_list()) {
        match (n.head(), point(n)) {
            (b"xy" | b"start" | b"mid" | b"end" | b"center", Some(p)) => f.point(n, motion.point(p))?,
            _ => move_points(f, n, motion)?,
        }
    }
    Ok(())
}

/// The points that say where a drawing is.
pub(super) fn points_of(shape: &Shape) -> Vec<Point> {
    match &shape.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(arc) => vec![arc.start, arc.mid, arc.end],
        ShapeKind::Circle { centre, .. } => vec![*centre],
        ShapeKind::Rect { a, b, .. } => vec![*a, *b],
        ShapeKind::Polygon(rings) => rings.concat(),
        ShapeKind::Bezier(points) => points.to_vec(),
    }
}
