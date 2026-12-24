//! The board's own shape.

use ecad_model::{Board, LayerId, LayerKind, Point, ShapeKind};
use i_overlay::core::fill_rule::FillRule;

use crate::Problem;
use crate::copper::{self, Outlines};

/// The board's outline and cut-outs, from the pieces drawn on its edge layer.
pub(super) fn outline(board: &Board) -> Result<Outlines, Problem> {
    const JOIN: f64 = 10_000.0;
    let edge = |l: LayerId| {
        board
            .layers
            .get(l.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Edge)
    };
    let mut closed = Outlines::new();
    let mut open: Vec<Vec<Point>> = Vec::new();
    let mut take = |kind: &ShapeKind, place: &dyn Fn(Point) -> Point| {
        let (points, whole) = match kind {
            ShapeKind::Line { start, end } => (vec![*start, *end], false),
            ShapeKind::Arc(a) => (a.flatten(5000), a.start == a.end),
            ShapeKind::Circle { centre, radius } => (copper::circle(*centre, *radius as f64), true),
            ShapeKind::Rect { a, b, radius } => (copper::rounded_box(*a, *b, *radius), true),
            ShapeKind::Polygon(rings) => {
                closed.extend(rings.iter().map(|r| r.iter().map(|&p| place(p)).collect::<Vec<_>>()));
                return;
            }
            ShapeKind::Bezier(p) => (copper::bezier(p), false),
        };
        let points: Vec<Point> = points.into_iter().map(place).collect();
        if whole { closed.push(points) } else { open.push(points) }
    };
    for s in board.shapes.iter().filter(|s| edge(s.layer)) {
        take(&s.kind, &|p| p);
    }
    for fp in board.footprints.iter() {
        for s in fp.shapes.iter().filter(|s| edge(s.layer)) {
            take(&s.kind, &|p| fp.place.apply(p));
        }
    }
    open.retain(|p| p.len() > 1);
    while let Some(mut chain) = open.pop() {
        while chain[0].distance(chain[chain.len() - 1]) > JOIN || chain.len() < 3 {
            let end = chain[chain.len() - 1];
            let near = |p: &Vec<Point>| p[0].distance(end).min(p[p.len() - 1].distance(end));
            let next = (0..open.len()).min_by(|&a, &b| near(&open[a]).total_cmp(&near(&open[b])));
            let Some(next) = next.filter(|&i| near(&open[i]) <= JOIN) else {
                return Err(Problem {
                    text: format!(
                        "The board outline is open at {:.2}, {:.2} mm. Join its ends, then run again.",
                        end.x as f64 * 1e-6,
                        end.y as f64 * 1e-6
                    ),
                    at: Some(end),
                });
            };
            let mut piece = open.swap_remove(next);
            if piece[0].distance(end) > piece[piece.len() - 1].distance(end) {
                piece.reverse();
            }
            chain.extend(piece.into_iter().skip(1));
        }
        closed.push(chain);
    }
    let joined = copper::join(&closed, FillRule::EvenOdd);
    if joined.is_empty() {
        return Err(Problem::new(
            "This board has no outline. Draw one on the edge layer, then run again.",
        ));
    }
    Ok(joined)
}
