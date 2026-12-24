//! Arcs, and the corners of outlines.

use ecad_model::{Arc3, Nm, Point};

use super::point;
use crate::Node;
use crate::notes::Notes;

/// How far a line that stands in for a curve may be from it.
pub(crate) const CURVE_TOLERANCE: Nm = 5_000;

fn arc3(node: Node) -> Option<Arc3> {
    Some(Arc3 {
        start: point(node.get("start")?)?,
        mid: point(node.get("mid")?)?,
        end: point(node.get("end")?)?,
    })
}

/// The corners of a `pts` list. Curved sides become short lines, since outlines hold only points.
pub(crate) fn points<'a>(pts: Node<'a>, notes: &mut Notes<'a>) -> Vec<Point> {
    let mut out = Vec::new();
    for corner in pts.args() {
        match corner.head() {
            b"xy" => match point(corner) {
                Some(corner) => out.push(corner),
                None => notes.problem("a point without two numbers", corner),
            },
            b"arc" => match arc3(corner) {
                Some(arc) => {
                    notes.approximate("a curved side of an outline", corner);
                    let mut arc = arc.flatten(CURVE_TOLERANCE);
                    if out.last() == arc.first() {
                        arc.remove(0);
                    }
                    out.extend(arc);
                }
                None => notes.problem("an arc without three points", corner),
            },
            _ => notes.unknown(corner),
        }
    }
    out
}
