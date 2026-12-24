//! The board's own shape, from what is drawn on its edge.

use ecad_model::{Board, LayerId, LayerKind, Nm, Placement, Point, Shape, ShapeKind};

use crate::items::{flat_curve, place_of, plain_box};
use crate::outline::{Ring, TOLERANCE, circle_inside};
use crate::region::Region;

/// Ends closer than this belong together.
const REACH: f64 = 10_000.0;

/// The board without its cut-outs. `None` when the lines do not close, and then nothing can be
/// said about what is inside.
pub(crate) fn board_edge(board: &Board) -> Option<Region> {
    let on_edge = |l: LayerId| {
        let layer = board.layers.get(l.0 as usize);
        layer.is_some_and(|l| l.kind == LayerKind::Edge)
    };
    let (mut closed, mut open) = (Vec::new(), Vec::new());
    let mut take = |shape: &Shape, place: Placement| {
        if on_edge(shape.layer) {
            let (line, whole) = middle_line(shape);
            let line = line.into_iter().map(|p| place.apply(p)).collect();
            if whole { &mut closed } else { &mut open }.push(line);
        }
    };
    board.shapes.iter().for_each(|s| take(s, Placement::default()));
    for footprint in board.footprints.iter() {
        let place = place_of(Some(footprint));
        footprint.shapes.iter().for_each(|s| take(s, place));
    }
    closed.extend(chains(open)?);
    let edge = Region::alternating(&closed);
    (!edge.is_empty()).then_some(edge)
}

/// The middle of a drawn line, and whether it closes on itself.
fn middle_line(shape: &Shape) -> (Ring, bool) {
    match &shape.kind {
        ShapeKind::Line { start, end } => (vec![*start, *end], false),
        ShapeKind::Arc(arc) => (arc.flatten(TOLERANCE), arc.start == arc.end),
        ShapeKind::Circle { centre, radius } => (circle_inside(*centre, *radius as f64), true),
        ShapeKind::Rect { a, b, radius } => (plain_box(*a, *b, *radius), true),
        ShapeKind::Polygon(rings) => (rings.first().cloned().unwrap_or_default(), true),
        ShapeKind::Bezier(points) => (flat_curve(*points), false),
    }
}

/// Joins lines end to end. `None` when one of them leads nowhere.
fn chains(mut open: Vec<Ring>) -> Option<Vec<Ring>> {
    let ends = |line: &Ring| line.first().copied().zip(line.last().copied());
    open.retain(|line| ends(line).is_some_and(|(a, b)| a != b || line.len() > 2));
    let mut closed = Vec::new();
    while let Some(mut chain) = open.pop() {
        loop {
            let (start, end) = ends(&chain)?;
            if chain.len() > 2 && start.distance(end) <= REACH {
                break;
            }
            let gap = |line: &Ring| ends(line).map_or(f64::MAX, |(a, b)| a.distance(end).min(b.distance(end)));
            let gaps = open.iter().map(gap).enumerate();
            let (next, _) = gaps
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|&(_, gap)| gap <= REACH)?;
            chain.extend(turned_to(open.swap_remove(next), end).into_iter().skip(1));
        }
        closed.push(chain);
    }
    Some(closed)
}

/// The line the way round that starts nearer to a point.
fn turned_to(mut line: Ring, start: Point) -> Ring {
    let away = |p: Option<&Point>| p.map_or(f64::MAX, |p| p.distance(start));
    if away(line.last()) < away(line.first()) {
        line.reverse();
    }
    line
}

/// The most a piece of copper may lie outside the board before all of it goes, as a share.
pub(crate) const MOST_OUTSIDE: f64 = 0.5;

/// Whether a piece is large enough to be worth asking whether it is on the board.
pub(crate) fn worth_asking(area: f64, min_width: Nm) -> bool {
    area >= 3.0 * min_width as f64 * min_width as f64
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{Fill, Layer, LineStyle, MM, NetId, Side};

    use super::*;

    fn board(kinds: Vec<ShapeKind>) -> Board {
        let edge = Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::Inner,
        };
        let shape = |kind| Shape {
            kind,
            width: 100_000,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        Board {
            layers: Arc::new(vec![edge]),
            shapes: Arc::new(kinds.into_iter().map(shape).collect()),
            ..Default::default()
        }
    }

    fn line(a: (Nm, Nm), b: (Nm, Nm)) -> ShapeKind {
        ShapeKind::Line {
            start: Point::new(a.0 * MM, a.1 * MM),
            end: Point::new(b.0 * MM, b.1 * MM),
        }
    }

    #[test]
    fn lines_in_any_order_make_a_board_with_a_cut_out() {
        let sides = [
            ((0, 0), (10, 0)),
            ((0, 10), (0, 0)),
            ((10, 10), (10, 0)),
            ((10, 10), (0, 10)),
        ];
        let mut kinds: Vec<ShapeKind> = sides.map(|(a, b)| line(a, b)).to_vec();
        assert_eq!(board_edge(&board(kinds.clone())).unwrap().area(), 1e14);
        kinds.push(ShapeKind::Rect {
            a: Point::new(2 * MM, 2 * MM),
            b: Point::new(4 * MM, 5 * MM),
            radius: 0,
        });
        assert_eq!(board_edge(&board(kinds.clone())).unwrap().area(), 1e14 - 6e12);
        kinds.push(line((7, 7), (8, 8)));
        assert_eq!(board_edge(&board(kinds)), None);
    }
}
