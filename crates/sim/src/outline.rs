//! The board's own shape.

use ecad_model::{Board, LayerId, LayerKind, Point, Shape, ShapeKind};
use i_overlay::core::fill_rule::FillRule;

use crate::Problem;
use crate::copper::{self, Outlines};

/// Ends this near to each other meet.
const JOIN: f64 = 10_000.0;

/// The board's outline and cut-outs, from the pieces drawn on its edge layer.
pub fn outline(board: &Board) -> Result<Outlines, Problem> {
    let Pieces { mut closed, mut open } = Pieces::of(board);
    while let Some(chain) = open.pop() {
        closed.push(close(chain, &mut open)?);
    }
    let joined = copper::join(&closed, FillRule::EvenOdd);
    if joined.is_empty() {
        return Err(Problem::new(
            "This board has no outline. Draw one on the edge layer, then run again.",
        ));
    }
    Ok(joined)
}

/// The straight pieces that are drawn on the edge layer, whether they meet or not. An arc is many short
/// ones.
pub fn pieces(board: &Board) -> Vec<[Point; 2]> {
    let Pieces { mut closed, open } = Pieces::of(board);
    closed.iter_mut().for_each(|ring| ring.extend(ring.first().copied()));
    let lines = closed.iter().chain(&open);
    lines
        .flat_map(|line| line.windows(2).map(|ends| [ends[0], ends[1]]))
        .collect()
}

/// The largest closed outline among some shapes. Lines that lead nowhere are passed over.
pub fn largest<'a>(shapes: impl Iterator<Item = &'a Shape>) -> Option<Vec<Point>> {
    let mut pieces = Pieces::default();
    shapes.for_each(|s| pieces.add(&s.kind, |p| p));
    pieces.open.retain(|p| p.len() > 1);
    let Pieces { mut closed, mut open } = pieces;
    while let Some(chain) = open.pop() {
        closed.extend(close(chain, &mut open));
    }
    let area = |r: &Vec<Point>| copper::area(&vec![r.clone()]);
    let largest = closed.into_iter().max_by(|a, b| area(a).total_cmp(&area(b)));
    largest.filter(|r| area(r) > 0.0)
}

/// What is drawn on a layer.
#[derive(Default)]
struct Pieces {
    closed: Outlines,
    /// Lines and arcs that have yet to be joined.
    open: Vec<Vec<Point>>,
}

impl Pieces {
    fn of(board: &Board) -> Self {
        let edge = |l: LayerId| {
            let layer = board.layers.get(l.0 as usize);
            layer.is_some_and(|l| l.kind == LayerKind::Edge)
        };
        let mut pieces = Self::default();
        for s in board.shapes.iter().filter(|s| edge(s.layer)) {
            pieces.add(&s.kind, |p| p);
        }
        for fp in board.footprints.iter() {
            for s in fp.shapes.iter().filter(|s| edge(s.layer)) {
                pieces.add(&s.kind, |p| fp.place.apply(p));
            }
        }
        pieces.open.retain(|p| p.len() > 1);
        pieces
    }

    fn add(&mut self, kind: &ShapeKind, place: impl Fn(Point) -> Point) {
        let (points, whole) = match kind {
            ShapeKind::Line { start, end } => (vec![*start, *end], false),
            ShapeKind::Arc(a) => (a.flatten(5000), a.start == a.end),
            ShapeKind::Circle { centre, radius } => (copper::circle(*centre, *radius as f64), true),
            ShapeKind::Rect { a, b, radius } => (copper::rounded_box(*a, *b, *radius), true),
            ShapeKind::Polygon(rings) => {
                let placed = rings.iter().map(|r| r.iter().map(|&p| place(p)).collect::<Vec<_>>());
                self.closed.extend(placed);
                return;
            }
            ShapeKind::Bezier(p) => (copper::bezier(p), false),
        };
        let points: Vec<Point> = points.into_iter().map(place).collect();
        if whole {
            self.closed.push(points)
        } else {
            self.open.push(points)
        }
    }
}

/// Adds the nearest piece to the end of the chain until it is back at its start.
fn close(mut chain: Vec<Point>, open: &mut Vec<Vec<Point>>) -> Result<Vec<Point>, Problem> {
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
    Ok(chain)
}
